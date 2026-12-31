use super::*;

fn saved_chain() -> ProjectDocument {
    let mut doc = paired::reopened(true);
    let [source, first, second, _] = doc.mixer_snapshot().channels.try_into().unwrap();
    for (tap, destination) in [
        (MixerTap::Pre, &first),
        (MixerTap::Pre, &first),
        (MixerTap::Post, &second),
    ] {
        mix(
            &mut doc,
            MixerEdit::AddSend {
                channel: source.id.clone(),
                tap,
                destination: destination.id.clone(),
            },
        );
    }
    let source = &doc.mixer_snapshot().channels[0];
    mix(
        &mut doc,
        MixerEdit::SetEntryEnabled {
            target: source.pre[1].id.clone(),
            enabled: false,
        },
    );
    mix(
        &mut doc,
        MixerEdit::SetSendAmount {
            target: source.pre[2].id.clone(),
            amount: 0.,
        },
    );
    mix(
        &mut doc,
        MixerEdit::SetChannelGates {
            target: first.id,
            muted: None,
            solo: Some(true),
        },
    );
    let xml = doc.project().unwrap().save_xml();
    let restored = load(&xml);
    assert_eq!(restored.project().unwrap().save_xml(), xml);
    let ids = |doc: &ProjectDocument| {
        let source = &doc.mixer_snapshot().channels[0];
        source
            .pre
            .iter()
            .chain(&source.post)
            .map(|entry| entry.send.as_ref().unwrap().parameter_id.clone())
            .collect::<Vec<_>>()
    };
    assert_eq!(ids(&doc), ids(&restored));
    restored
}

#[test]
fn shared_chains_keep_each_send_owner_gate_and_amount_in_authored_order() {
    let doc = saved_chain();
    let source = &doc.mixer_snapshot().channels[0];
    let entries = source.pre.iter().chain(&source.post).collect::<Vec<_>>();
    let (score, plan) = doc.prepare_clips(false, Default::default()).unwrap();
    // The ordinary Score profile still limits source Pre to two Sends.
    let ordinary = doc.to_realtime_engine_plan().unwrap();
    assert!(!ordinary.can_share_mixer_with_launcher(&doc, &plan));
    assert!(doc.prepare_live_mixer_routing(&ordinary).is_err());
    let stock = &score.startup.mixer_gate_bindings.as_ref().unwrap().gates;
    assert_eq!(stock.len(), 9);
    for layout in [
        doc.prepare_shared_mixer_routing(&score, &plan).unwrap(),
        doc.prepare_shared_cold_mixer_routing(&score, &plan)
            .unwrap(),
    ] {
        assert!(layout.matches_shared_plan(&score, &plan));
        assert!(layout.matches_shared_startup_layout(&doc));
        assert_eq!(layout.graph.chains[0], [1024, 1025, 1026]);
        assert_eq!(layout.graph.chains[1], [1027, 1028]);
        let owners = layout.dynamic_owners().unwrap();
        let state = layout.live_state(&plan, &doc).unwrap();
        assert_eq!(owners.controls().len(), 5);
        for (i, entry) in entries.iter().enumerate() {
            let id = &entry.send.as_ref().unwrap().parameter_id;
            let token = layout.send_token(&entry.id).unwrap();
            let route = &layout.graph.sends[i];
            let owner = &owners.controls()[i];
            let gate = &stock[i];
            assert_eq!(gate.locator.entry_identity, format!("send:{id}"));
            assert_eq!(
                gate.locator.chain_kind,
                Some(if i < 3 { "pre" } else { "post" })
            );
            assert_eq!(
                gate.locator.chain_index,
                Some(if i < 3 { i } else { i - 3 })
            );
            assert_eq!(gate.initial, [0, 0, 1, 1, 0][i]);
            assert_eq!(route.gate, f64::from(gate.initial));
            assert_eq!(route.enabled, i != 1);
            assert_eq!(route.amount, [0.625, 1., 0., 0.375, 1.][i]);
            assert_eq!(route.destination, [2, 1, 1, 1, 2][i]);
            assert_eq!(route.token, token);
            assert_eq!((&owner.owner, &owner.parameter_id), (&entry.id, id));
            assert_eq!((owner.token, owner.amount), (token, route.amount));
            for (j, other) in entries.iter().enumerate() {
                assert_eq!(state.dynamic_preview(&other.id, id, 0.5), i == j);
            }
        }
        // Output gates follow render order. Graph slots keep authored order.
        let channels = doc.mixer_snapshot().channels;
        for (ordinal, slot) in [0, 2, 1, 3].into_iter().enumerate() {
            let strip = &layout.graph.strips[slot];
            let gate = &stock[5 + ordinal];
            let parameter = doc
                .mixer_control_parameter_id(&channels[slot].id, None)
                .unwrap();
            assert_eq!(gate.locator.entry_identity, format!("output:{parameter}"));
            assert_eq!(gate.locator.channel_ordinal, ordinal);
            assert_eq!(strip.gate, f64::from(gate.initial));
        }
        let mut changed = doc.clone();
        mix(
            &mut changed,
            MixerEdit::SetSendAmount {
                target: source.pre[2].id.clone(),
                amount: 0.125,
            },
        );
        assert!(layout.matches_shared_startup_layout(&changed));
        let mut proposal = changed.live_mixer_routing_update(&layout).unwrap();
        assert!(proposal.resolve_dynamic(&owners, 4, 4).is_err());
        let next = proposal.resolve_dynamic(&owners, 4, 5).unwrap();
        let mut expected = layout.graph.clone();
        expected.sends[2].amount = 0.125;
        assert_eq!(proposal.graph(), &expected);
        assert_eq!(next.controls()[2].amount, 0.125);
        assert_eq!(owners.controls()[2].amount, 0.);
    }
}

#[test]
fn gate_receipts_skip_disabled_sends_and_keep_zero_amount_routes() {
    let mut doc = saved_chain();
    let channels = doc.mixer_snapshot().channels;
    let (score, plan) = doc.prepare_clips(true, Default::default()).unwrap();
    let startup = doc
        .prepare_shared_cold_mixer_routing(&score, &plan)
        .unwrap();
    let owners = startup.dynamic_owners().unwrap();
    let change = mix(
        &mut doc,
        MixerEdit::SetSendDestination {
            target: channels[0].pre[1].id.clone(),
            destination: channels[2].id.clone(),
        },
    );
    assert!(!startup.matches_shared_startup_layout(&doc));
    doc.replay(&change.inverse).unwrap();
    assert!(startup.matches_shared_startup_layout(&doc));
    mix(
        &mut doc,
        MixerEdit::SetChannelGates {
            target: channels[1].id.clone(),
            muted: None,
            solo: Some(false),
        },
    );
    let mut gates = doc.live_mixer_routing_gates(&startup).unwrap();
    assert!(gates.resolve_dynamic(&owners, 4, 4).is_err());
    let updated = gates.resolve_dynamic(&owners, 4, 5).unwrap();
    assert_eq!(owners.controls(), updated.controls());
    let mut expected = startup.graph.clone();
    for send in &mut expected.sends {
        send.gate = if send.enabled { 1. } else { 0. };
    }
    for strip in &mut expected.strips {
        strip.gate = 1.;
    }
    assert_eq!(gates.graph(), &expected);
}

#[test]
fn disabled_sends_share_the_global_token_limit_across_taps() {
    let doc = saved_send(MixerTap::Post);
    let xml = doc.project().unwrap().save_xml();
    let name = doc.mixer_snapshot().channels[1].name.clone();
    let send = format!("<send><sendChannel>{name}</sendChannel><enabled>false</enabled></send>");
    for count in [1023, 1024] {
        let input = xml.replacen(
            r#"<effectsChain bin="pre"/>"#,
            &format!(
                r#"<effectsChain bin="pre">{}</effectsChain>"#,
                send.repeat(count)
            ),
            1,
        );
        let saved = load(&input).project().unwrap().save_xml();
        let reopened = load(&saved);
        let (score, plan) = reopened.prepare_clips(false, Default::default()).unwrap();
        for layout in [
            reopened.prepare_shared_mixer_routing(&score, &plan),
            reopened.prepare_shared_cold_mixer_routing(&score, &plan),
        ] {
            if count == 1023 {
                let layout = layout.unwrap();
                assert!(layout.matches_shared_startup_layout(&reopened));
                assert_eq!(layout.graph.sends.len(), 1024);
                assert_eq!(layout.graph.chains[1], [2047]);
                assert_eq!(layout.dynamic_owners().unwrap().controls().len(), 1024);
            } else {
                assert!(layout.is_err());
            }
        }
        assert_eq!(score.startup.csd_text, plan.playback.csd_text);
    }
}
