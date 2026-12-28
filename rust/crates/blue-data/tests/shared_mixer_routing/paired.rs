use super::*;

// Create Post first so distinct destinations run in reverse strip order.
pub(super) fn reopened(distinct: bool) -> ProjectDocument {
    let mut doc = saved_send(MixerTap::Post);
    if distinct {
        mix(&mut doc, MixerEdit::AddSubchannel {});
    }
    let channels = doc.mixer_snapshot().channels;
    mix(
        &mut doc,
        MixerEdit::AddSend {
            channel: channels[0].id.clone(),
            tap: MixerTap::Pre,
            destination: channels[channels.len() - 2].id.clone(),
        },
    );
    let target = doc.mixer_snapshot().channels[0].pre[0].id.clone();
    mix(
        &mut doc,
        MixerEdit::SetSendAmount {
            target,
            amount: 0.625,
        },
    );
    let xml = doc.project().unwrap().save_xml();
    let reopened = load(&xml);
    assert_eq!(reopened.project().unwrap().save_xml(), xml);
    reopened
}

#[test]
fn each_saved_tap_keeps_its_writer_and_destination() {
    for distinct in [false, true] {
        let doc = reopened(distinct);
        let xml = doc.project().unwrap().save_xml();
        let channels = doc.mixer_snapshot().channels;
        let source = &channels[0];
        let ordinary = doc.to_realtime_engine_plan().unwrap();
        for metered in [false, true] {
            let (score, plan) = doc.prepare_clips(metered, Default::default()).unwrap();
            assert_eq!(
                ordinary.can_share_mixer_with_launcher(&doc, &plan),
                !metered
            );
            let prefix = score
                .startup
                .csd_text
                .split_once("\tinstr BlueMixer")
                .unwrap()
                .0;
            assert!(prefix.contains("ga_bluemix_0_0 +="));
            assert_eq!(
                score
                    .startup
                    .meter_binding_map
                    .as_ref()
                    .map(|m| m.entries.len()),
                metered.then_some(channels.len())
            );
            for layout in [
                doc.prepare_shared_mixer_routing(&score, &plan).unwrap(),
                doc.prepare_shared_cold_mixer_routing(&score, &plan)
                    .unwrap(),
            ] {
                assert!(layout.matches_shared_startup_layout(&doc));
                assert!(layout.matches_shared_plan(&score, &plan));
                assert_eq!(
                    layout.dynamic_route_keys().unwrap(),
                    doc.dynamic_route_keys()
                );
                assert!(layout.csd_text.starts_with(prefix));
                let owners = layout.dynamic_owners().unwrap();
                assert_eq!(owners.controls().len(), 2);
                let state = layout.live_state(&plan, &doc).unwrap();
                for (tap, entry, amount, destination) in [
                    (0, &source.pre[0], 0.625, if distinct { 2 } else { 1 }),
                    (1, &source.post[0], 0.375, 1),
                ] {
                    let parameter = &entry.send.as_ref().unwrap().parameter_id;
                    let token = layout.send_token(&entry.id).unwrap();
                    assert_eq!(layout.graph.chains[tap], [token]);
                    let send = &layout.graph.sends[tap];
                    assert_eq!(
                        (send.token, send.destination, send.amount),
                        (token, destination, amount)
                    );
                    let target = &owners.controls()[tap];
                    assert_eq!(
                        (&target.owner, &target.parameter_id),
                        (&entry.id, parameter)
                    );
                    assert_eq!(
                        (target.token, target.incarnation, target.amount),
                        (token, 1, amount)
                    );
                    assert!(state.dynamic_preview(&entry.id, parameter, 0.5));
                    assert!(state.manual_preview(&entry.id, parameter, 0.5).is_err());
                }
            }
            assert_eq!(score.startup.csd_text, plan.playback.csd_text);
            assert_eq!(doc.project().unwrap().save_xml(), xml);
        }
    }
}

#[test]
fn post_amount_can_change_but_a_switch_or_destination_swap_requires_restoration() {
    let mut doc = reopened(true);
    let [source, first, second, _] = doc.mixer_snapshot().channels.try_into().unwrap();
    let pre = source.pre[0].id.clone();
    let post = source.post[0].id.clone();
    mix(
        &mut doc,
        MixerEdit::SetEntryEnabled {
            target: pre.clone(),
            enabled: false,
        },
    );
    let (score, plan) = doc.prepare_clips(false, Default::default()).unwrap();
    let layout = doc.prepare_shared_mixer_routing(&score, &plan).unwrap();
    assert_eq!(layout.graph.sends[0].gate, 0.);
    assert_eq!(layout.graph.sends[1].gate, 1.);
    let amount = mix(
        &mut doc,
        MixerEdit::SetSendAmount {
            target: post.clone(),
            amount: 0.125,
        },
    );
    assert!(layout.matches_shared_startup_layout(&doc));
    let proposal = doc.live_mixer_routing_update(&layout).unwrap();
    assert_eq!(proposal.graph().sends[0], layout.graph.sends[0]);
    assert_eq!(proposal.graph().sends[1].amount, 0.125);
    let switch = mix(
        &mut doc,
        MixerEdit::SetEntryEnabled {
            target: post.clone(),
            enabled: false,
        },
    );
    assert!(!layout.matches_shared_startup_layout(&doc));
    doc.replay(&switch.inverse).unwrap();
    assert!(layout.matches_shared_startup_layout(&doc));
    let a = mix(
        &mut doc,
        MixerEdit::SetSendDestination {
            target: pre,
            destination: first.id,
        },
    );
    let b = mix(
        &mut doc,
        MixerEdit::SetSendDestination {
            target: post,
            destination: second.id,
        },
    );
    assert_eq!(
        layout.dynamic_route_keys().unwrap(),
        doc.dynamic_route_keys()
    );
    assert!(!layout.matches_shared_startup_layout(&doc));
    let (fresh, pass) = doc.prepare_clips(false, Default::default()).unwrap();
    let swapped = doc.prepare_shared_mixer_routing(&fresh, &pass).unwrap();
    assert!(swapped.matches_shared_startup_layout(&doc));
    assert!(!swapped.matches_shared_plan(&score, &plan));
    doc.replay(&b.inverse).unwrap();
    assert!(!layout.matches_shared_startup_layout(&doc));
    doc.replay(&a.inverse).unwrap();
    assert!(layout.matches_shared_startup_layout(&doc));
    doc.replay(&amount.inverse).unwrap();
    assert_eq!(
        doc.live_mixer_routing_update(&layout).unwrap().graph(),
        &layout.graph
    );
}

#[test]
fn solo_selects_only_its_saved_destination_and_both_taps_when_shared() {
    for distinct in [false, true] {
        let mut doc = reopened(distinct);
        let target = doc.mixer_snapshot().channels[1].id.clone();
        mix(
            &mut doc,
            MixerEdit::SetChannelGates {
                target,
                muted: None,
                solo: Some(true),
            },
        );
        let (score, plan) = doc.prepare_clips(true, Default::default()).unwrap();
        let layout = doc.prepare_shared_mixer_routing(&score, &plan).unwrap();
        let stock = &score.startup.mixer_gate_bindings.as_ref().unwrap().gates;
        for (tap, name) in ["pre", "post"].into_iter().enumerate() {
            let gate = stock
                .iter()
                .find(|gate| gate.locator.chain_kind == Some(name))
                .unwrap();
            assert_eq!(gate.initial, u8::from(!distinct || tap == 1));
            assert_eq!(layout.graph.sends[tap].gate, f64::from(gate.initial));
        }
        assert_eq!(layout.graph.strips[0].gate, 0.);
    }
}

#[test]
fn idle_subchannels_are_allowed_but_subchannel_sends_still_wait() {
    let mut doc = reopened(true);
    let [source, first, _, master] = doc.mixer_snapshot().channels.try_into().unwrap();
    for edit in [
        MixerEdit::SetSendDestination {
            target: source.pre[0].id.clone(),
            destination: first.id.clone(),
        },
        MixerEdit::AddSend {
            channel: first.id,
            tap: MixerTap::Post,
            destination: master.id,
        },
        MixerEdit::AddSubchannel {},
    ] {
        let idle = !matches!(edit, MixerEdit::AddSend { .. });
        let change = mix(&mut doc, edit);
        let (score, plan) = doc.prepare_clips(false, Default::default()).unwrap();
        for prepared in [
            doc.prepare_shared_mixer_routing(&score, &plan),
            doc.prepare_shared_cold_mixer_routing(&score, &plan),
        ] {
            assert_eq!(prepared.is_ok(), idle);
        }
        assert_eq!(plan.playback.csd_text, score.startup.csd_text);
        doc.replay(&change.inverse).unwrap();
    }
}

#[test]
fn moving_post_after_pre_requires_a_new_catalog_but_still_allows_score_first() {
    let mut doc = reopened(true);
    let (score, plan) = doc.prepare_clips(false, Default::default()).unwrap();
    let original = doc.prepare_shared_mixer_routing(&score, &plan).unwrap();
    let source = &doc.mixer_snapshot().channels[0];
    let change = mix(
        &mut doc,
        MixerEdit::MoveEntry {
            target: source.post[0].id.clone(),
            tap: MixerTap::Pre,
            index: 1,
        },
    );
    // Moving across the tap boundary keeps the flattened owner sequence.
    assert_eq!(
        original.dynamic_route_keys().unwrap(),
        doc.dynamic_route_keys()
    );
    assert!(!original.matches_shared_startup_layout(&doc));
    let saved = load(&doc.project().unwrap().save_xml());
    let ordinary = saved.to_realtime_engine_plan().unwrap();
    let (fresh, pass) = saved.prepare_clips(false, Default::default()).unwrap();
    assert!(ordinary.can_share_mixer_with_launcher(&saved, &pass));
    for startup in [
        saved.prepare_shared_mixer_routing(&fresh, &pass).unwrap(),
        saved
            .prepare_shared_cold_mixer_routing(&fresh, &pass)
            .unwrap(),
    ] {
        assert!(startup.matches_shared_startup_layout(&saved));
        assert_eq!(startup.graph.chains[0], [1024, 1025]);
        assert!(startup.graph.chains[1].is_empty());
        assert_eq!(startup.graph.sends[0].destination, 2);
        assert_eq!(startup.graph.sends[1].destination, 1);
    }
    doc.replay(&change.inverse).unwrap();
    assert!(original.matches_shared_startup_layout(&doc));
}
