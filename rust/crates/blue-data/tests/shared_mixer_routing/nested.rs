use super::*;

// Stored as Stem, FX, Feed. Execution is Feed -> FX -> Stem. FX also
// feeds Stem through its main output, in parallel with both tap paths.
fn saved() -> ProjectDocument {
    let mut doc = load(&score_and_clips());
    for _ in 0..3 {
        mix(&mut doc, MixerEdit::AddSubchannel {});
    }
    let [source, stem, fx, feed, _] = doc.mixer_snapshot().channels.try_into().unwrap();
    for (from, to) in [(source, &feed), (fx.clone(), &stem)] {
        mix(
            &mut doc,
            MixerEdit::SetOutput {
                target: from.id,
                destination: to.id.clone(),
            },
        );
    }
    for (owner, tap, target) in [
        (&feed, MixerTap::Post, &fx),
        (&fx, MixerTap::Pre, &stem),
        (&fx, MixerTap::Pre, &stem),
        (&fx, MixerTap::Post, &stem),
    ] {
        mix(
            &mut doc,
            MixerEdit::AddSend {
                channel: owner.id.clone(),
                tap,
                destination: target.id.clone(),
            },
        );
    }
    let channels = doc.mixer_snapshot().channels;
    mix(
        &mut doc,
        MixerEdit::SetEntryEnabled {
            target: channels[2].pre[0].id.clone(),
            enabled: false,
        },
    );
    mix(
        &mut doc,
        MixerEdit::SetChannelGates {
            target: fx.id,
            muted: None,
            solo: Some(true),
        },
    );
    let xml = doc.project().unwrap().save_xml();
    let reopened = load(&xml);
    assert_eq!(reopened.project().unwrap().save_xml(), xml);
    reopened
}

#[test]
fn nested_taps_keep_gate_and_control_owners_when_dependencies_reverse_storage_order() {
    let doc = saved();
    let channels = doc.mixer_snapshot().channels;
    let fx = &channels[2];
    let entries = [&fx.pre[0], &fx.pre[1], &fx.post[0], &channels[3].post[0]];
    let (score, plan) = doc.prepare_clips(true, Default::default()).unwrap();
    let stock = &score.startup.mixer_gate_bindings.as_ref().unwrap().gates;
    assert_eq!(stock.len(), 9);
    for layout in [
        doc.prepare_shared_mixer_routing(&score, &plan).unwrap(),
        doc.prepare_shared_cold_mixer_routing(&score, &plan)
            .unwrap(),
    ] {
        assert!(layout.matches_shared_startup_layout(&doc));
        assert!(layout.matches_shared_plan(&score, &plan));
        assert_eq!(layout.graph.chains[4], [1024, 1025]);
        assert_eq!(layout.graph.chains[5], [1026]);
        assert_eq!(layout.graph.chains[7], [1027]);
        assert_eq!(layout.graph.strips[2].output, 1);
        let owners = layout.dynamic_owners().unwrap();
        let state = layout.live_state(&plan, &doc).unwrap();
        for (index, entry) in entries.iter().enumerate() {
            let id = &entry.send.as_ref().unwrap().parameter_id;
            let route = &layout.graph.sends[index];
            let gate = &stock[[3, 4, 5, 1][index]];
            assert_eq!(gate.locator.entry_identity, format!("send:{id}"));
            assert_eq!(gate.locator.channel_ordinal, [2, 2, 2, 1][index]);
            assert_eq!(route.destination, [1, 1, 1, 2][index]);
            assert_eq!(route.enabled, index != 0);
            assert_eq!(route.gate, f64::from(gate.initial));
            assert_eq!(route.gate, [0., 1., 1., 1.][index]);
            let control = &owners.controls()[index];
            assert_eq!((&control.owner, &control.parameter_id), (&entry.id, id));
            assert_eq!(control.token, route.token);
            assert_eq!(layout.send_token(&entry.id), Some(route.token));
            assert!(state.dynamic_preview(&entry.id, id, 0.25));
        }
        for (ordinal, slot) in [0, 3, 2, 1, 4].into_iter().enumerate() {
            let output = &stock[[0, 2, 6, 7, 8][ordinal]];
            assert_eq!(output.locator.channel_ordinal, ordinal);
            assert_eq!(layout.graph.strips[slot].gate, f64::from(output.initial));
        }
        let mut proposal = doc.live_mixer_routing_update(&layout).unwrap();
        assert!(proposal.resolve_dynamic(&owners, 5, 3).is_err());
        proposal.resolve_dynamic(&owners, 5, 4).unwrap();
        assert_eq!(proposal.graph(), &layout.graph);
    }
}

#[test]
fn pending_nested_routes_require_the_original_tap_destination_and_switch() {
    let mut doc = saved();
    let channels = doc.mixer_snapshot().channels;
    let (score, plan) = doc.prepare_clips(false, Default::default()).unwrap();
    let startup = doc.prepare_shared_mixer_routing(&score, &plan).unwrap();
    let target = channels[3].post[0].id.clone();
    for edit in [
        MixerEdit::MoveSend {
            target: target.clone(),
            channel: channels[3].id.clone(),
            tap: MixerTap::Pre,
        },
        MixerEdit::SetSendDestination {
            target: target.clone(),
            destination: channels[1].id.clone(),
        },
        MixerEdit::SetEntryEnabled {
            target: target.clone(),
            enabled: false,
        },
    ] {
        let change = mix(&mut doc, edit);
        assert!(!startup.matches_shared_startup_layout(&doc));
        doc.replay(&change.inverse).unwrap();
        assert!(startup.matches_shared_startup_layout(&doc));
    }
    mix(
        &mut doc,
        MixerEdit::SetSendAmount {
            target,
            amount: 0.25,
        },
    );
    assert!(startup.matches_shared_startup_layout(&doc));
    let mut expected = startup.graph.clone();
    expected.sends[3].amount = 0.25;
    assert_eq!(
        doc.live_mixer_routing_update(&startup).unwrap().graph(),
        &expected
    );
}

fn disabled_routes(target: &str, count: usize) -> String {
    let send = format!("<send><sendChannel>{target}</sendChannel><enabled>false</enabled></send>");
    score_and_clips().replacen(
        "</channelList>",
        &format!(
            r#"</channelList><channelList list="subChannels">
            <channel><name>Stem</name><effectsChain bin="pre">{}</effectsChain></channel>
            <channel><name>Feed</name><outChannel>Stem</outChannel></channel>
            <channel><name>FX Bus</name></channel></channelList>"#,
            send.repeat(count)
        ),
        1,
    )
}

#[test]
fn dormant_feedback_and_aliases_cannot_enter_the_shared_graph() {
    for target in ["Stem", "Feed", "FX_Bus", "Missing"] {
        let doc = load(&disabled_routes(target, 1));
        let before = doc.project().unwrap().save_xml();
        if let Ok((score, plan)) = doc.prepare_clips(false, Default::default()) {
            assert!(doc.prepare_shared_mixer_routing(&score, &plan).is_err());
            assert!(
                doc.prepare_shared_cold_mixer_routing(&score, &plan)
                    .is_err()
            );
        }
        assert_eq!(doc.project().unwrap().save_xml(), before);
    }
}

#[test]
fn zero_level_does_not_make_a_feedback_path_safe() {
    for (target, valid) in [("FX Bus", true), ("Feed", false), ("Stem", false)] {
        let xml = disabled_routes(target, 1).replace(
            "<enabled>false</enabled></send>",
            "<enabled>true</enabled><level>0</level></send>",
        );
        let doc = load(&xml);
        let strip = &doc.mixer_snapshot().channels[1];
        assert_eq!(strip.name, "Stem");
        assert!(strip.pre[0].enabled);
        assert_eq!(strip.pre[0].send.as_ref().unwrap().amount, 0.);
        match doc.prepare_clips(false, Default::default()) {
            Ok((score, plan)) => {
                assert_eq!(
                    doc.prepare_shared_mixer_routing(&score, &plan).is_ok(),
                    valid
                );
                assert_eq!(
                    doc.prepare_shared_cold_mixer_routing(&score, &plan).is_ok(),
                    valid
                );
            }
            Err(error) => assert!(!valid, "{target}: {error:?}"),
        }
    }
}

#[test]
fn disabled_nested_sends_count_against_the_same_bank_as_source_sends() {
    for count in [1023, 1024] {
        let xml = disabled_routes("FX Bus", count).replacen(
            r#"<effectsChain bin="post"/>"#,
            r#"<effectsChain bin="post"><send><sendChannel>Stem</sendChannel></send></effectsChain>"#,
            1,
        );
        let doc = load(&xml);
        let (score, plan) = doc.prepare_clips(false, Default::default()).unwrap();
        for result in [
            doc.prepare_shared_mixer_routing(&score, &plan),
            doc.prepare_shared_cold_mixer_routing(&score, &plan),
        ] {
            if count == 1023 {
                let startup = result.unwrap();
                assert_eq!(startup.graph.chains[2].len(), count);
                assert_eq!(startup.graph.sends.len(), 1024);
                assert_eq!(startup.graph.sends.last().unwrap().token, 2047);
                assert!(startup.matches_shared_startup_layout(&doc));
            } else {
                assert!(result.is_err());
            }
        }
    }
}
