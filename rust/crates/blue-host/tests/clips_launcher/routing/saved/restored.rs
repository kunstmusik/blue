use super::*;

#[test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and shared-host Csound"]
fn removing_a_nested_main_destination_falls_back_to_master_until_undo() {
    // Compile the upstream bus, then add its destination while sounding.
    // This gives the destination its own dynamic fader and meter receipt.
    let mut doc = study();
    apply_edit(&mut doc, MixerEdit::AddSubchannel {});
    let [source, upstream, _] = doc.mixer_snapshot().channels.try_into().unwrap();
    apply_edit(
        &mut doc,
        MixerEdit::SetOutput {
            target: source.id,
            destination: upstream.id.clone(),
        },
    );
    apply_edit(
        &mut doc,
        MixerEdit::SetChannelLevel {
            target: upstream.id,
            level: -3.,
        },
    );
    let mut doc = reopen(&doc);
    let root = Capture::new();
    let path = "restored.pcm";
    let (mut session, startup, low, initial) = start_saved(&doc, &root, path, Some(3));
    let first = frame(&initial);
    check_held(&state_after(&mut session, first + 12_000), &initial, &low);
    let publish = |session: &mut EngineSession, doc: &ProjectDocument, revision| {
        let at = adopt(
            session,
            doc,
            doc.live_mixer_routing_update(&startup).unwrap(),
            revision,
        );
        check_held(&state_after(session, at + 12_000), &initial, &low);
        at
    };

    apply_edit(&mut doc, MixerEdit::AddSubchannel {});
    let [_, upstream, bus, master] = doc.mixer_snapshot().channels.try_into().unwrap();
    apply_edit(
        &mut doc,
        MixerEdit::SetChannelLevel {
            target: bus.id.clone(),
            level: -9.,
        },
    );
    publish(&mut session, &doc, 1);
    apply_edit(
        &mut doc,
        MixerEdit::SetOutput {
            target: upstream.id,
            destination: bus.id.clone(),
        },
    );
    let nested = publish(&mut session, &doc, 2);
    let routed = doc.mixer_snapshot();
    let fader = |session: &EngineSession| {
        session
            .confirmed_dynamic_routes()
            .unwrap()
            .iter()
            .find(|c| {
                c.target().owner == bus.id
                    && c.target().kind == blue_data::project::DynamicMixerKind::Level
            })
            .unwrap()
            .clone()
    };
    let original = fader(&session);
    let removed = apply_edit(
        &mut doc,
        MixerEdit::RemoveSubchannel {
            target: bus.id.clone(),
        },
    );
    let fallback = publish(&mut session, &doc, 3);
    assert_eq!(
        doc.mixer_snapshot().channels[1].output_target,
        Some(master.id)
    );
    assert!(matches!(
        session.write_dynamic_mixer_control(&original, -21.),
        Err(DeliveryError::Fenced)
    ));
    let (_, extra) = session.observe_clips_with_meters().unwrap();
    assert!(extra.unwrap().bindings.is_empty());

    doc.replay(&removed.inverse).unwrap();
    assert_eq!(doc.mixer_snapshot(), routed);
    let restored = publish(&mut session, &doc, 4);
    let fresh = fader(&session);
    assert!(fresh.target().incarnation > original.target().incarnation);
    assert_eq!(fresh.target().parameter_id, original.target().parameter_id);
    assert!(matches!(
        session.write_dynamic_mixer_control(&original, -21.),
        Err(DeliveryError::Fenced)
    ));
    let (_, extra) = session.observe_clips_with_meters().unwrap();
    let extra = extra.unwrap();
    assert_eq!(extra.bindings.len(), 1);
    assert_eq!(extra.bindings[0].owner, bus.id);
    assert_eq!(extra.bindings[0].incarnation, fresh.target().incarnation);

    let fenced = session.clips_state().unwrap().frame;
    check_held(&state_after(&mut session, fenced + 12_000), &initial, &low);
    session.write_dynamic_mixer_control(&fresh, -3.).unwrap();
    let preview = session.clips_state().unwrap().frame;
    check_held(&state_after(&mut session, preview + 12_000), &initial, &low);
    session
        .write_dynamic_mixer_control(&fresh, fresh.target().amount)
        .unwrap();
    session.stop().unwrap();

    let pcm = mono(&root.0.join(path));
    // The source goes through the saved -3 dB bus and -6 dB Master
    // throughout. Only the middle destination contributes the extra trim.
    for (at, trim) in [
        (first, 0.),
        (nested, -9.),
        (fallback, 0.),
        (restored, -9.),
        (fenced, -9.),
        (preview, -3.),
    ] {
        let expected = 0.12 * 10_f64.powf((-3. + trim - 6.) / 20.);
        let measured = gain(&pcm, at + 4800, 220.);
        assert!(
            (measured - expected).abs() < 1e-5,
            "at {at}: measured {measured}, expected {expected}"
        );
    }
}
