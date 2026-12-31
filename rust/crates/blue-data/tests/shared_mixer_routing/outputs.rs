use super::*;

fn with_buses(buses: &str) -> String {
    score_and_clips().replacen(
        "</channelList>",
        &format!(r#"</channelList><channelList list="subChannels">{buses}</channelList>"#),
        1,
    )
}

// Stored slots 1..4 render in reverse order. Both active paths merge
// into Stem, while Spare has neither an input nor a chain.
fn nested() -> String {
    with_buses(
        r#"
        <channel><name>Stem</name><outChannel>Master</outChannel><level>-3</level></channel>
        <channel><name>Spare</name><outChannel>Master</outChannel></channel>
        <channel><name>FX Bus</name><outChannel>Stem</outChannel><solo>true</solo></channel>
        <channel><name>Late</name><outChannel>Stem</outChannel></channel>"#,
    )
    .replacen("<outChannel>Master", "<outChannel>FX Bus", 1)
    .replacen(
        r#"<effectsChain bin="post"/>"#,
        r#"<effectsChain bin="post"><send><sendChannel>Late</sendChannel></send></effectsChain>"#,
        1,
    )
}

fn reopened() -> ProjectDocument {
    let xml = load(&nested()).project().unwrap().save_xml();
    let doc = load(&xml);
    assert_eq!(doc.project().unwrap().save_xml(), xml);
    doc
}

#[test]
fn shared_gates_and_meter_taps_follow_the_stored_owner_in_render_order() {
    let doc = reopened();
    let channels = doc.mixer_snapshot().channels;
    let ordinary = doc.to_realtime_engine_plan().unwrap();
    let (score, plan) = doc.prepare_clips(false, Default::default()).unwrap();
    assert!(ordinary.can_share_mixer_with_launcher(&doc, &plan));
    assert!(doc.prepare_shared_mixer_routing(&score, &plan).is_ok());

    let (score, plan) = doc.prepare_clips(true, Default::default()).unwrap();
    let meters = &score.startup.meter_binding_map.as_ref().unwrap().entries;
    let gates = &score.startup.mixer_gate_bindings.as_ref().unwrap().gates;
    assert_eq!(gates.len(), 7);
    for layout in [
        doc.prepare_shared_mixer_routing(&score, &plan).unwrap(),
        doc.prepare_shared_cold_mixer_routing(&score, &plan)
            .unwrap(),
    ] {
        assert!(layout.matches_shared_startup_layout(&doc));
        assert!(layout.matches_shared_plan(&score, &plan));
        let state = layout.live_state(&plan, &doc).unwrap();
        assert_eq!(layout.graph.sends[0].destination, 4);
        assert_eq!(layout.graph.sends[0].gate, 0.);
        let mut branches = layout.csd_text.as_str();
        for (ordinal, slot) in [0, 4, 3, 2, 1, 5].into_iter().enumerate() {
            let channel = &channels[slot];
            let strip = &layout.graph.strips[slot];
            assert_eq!(strip.output, [3, 5, 5, 1, 1, u16::MAX][slot]);
            assert_eq!(strip.gate, [1., 1., 0., 1., 0., 1.][slot]);
            let parameter = doc.mixer_control_parameter_id(&channel.id, None).unwrap();
            assert!(state.manual_preview(&channel.id, parameter, -9.).is_ok());
            let gate = &gates[ordinal + 1];
            assert_eq!(gate.locator.entry_identity, format!("output:{parameter}"));
            assert_eq!(gate.locator.channel_ordinal, ordinal);
            assert_eq!(strip.gate, f64::from(gate.initial));
            let meter = &meters[slot];
            assert_eq!(meter.display_name, channel.name);
            let marker = format!("kBlueRouteSlot == {slot} then");
            branches = branches.split_once(&marker).unwrap().1;
            let branch = branches.split("elseif kBlueRouteSlot ==").next().unwrap();
            assert!(branch.contains(&format!("kMixGateState_{} init ", gate.ordinal)));
            for lane in 0..2 {
                assert!(branch.contains(&format!("\"bm_meter_rms_{}_{lane}\"", meter.csd_key)));
            }
        }
    }
}

#[test]
fn pending_output_matches_only_the_original_destination_even_on_silent_strips() {
    let mut doc = reopened();
    let channels = doc.mixer_snapshot().channels;
    let (score, plan) = doc.prepare_clips(false, Default::default()).unwrap();
    let layout = doc
        .prepare_shared_cold_mixer_routing(&score, &plan)
        .unwrap();
    for (from, to) in [(0, 4), (1, 2), (2, 1), (3, 5), (4, 3)] {
        let change = mix(
            &mut doc,
            MixerEdit::SetOutput {
                target: channels[from].id.clone(),
                destination: channels[to].id.clone(),
            },
        );
        assert_eq!(
            layout.dynamic_route_keys().unwrap(),
            doc.dynamic_route_keys()
        );
        assert!(!layout.matches_shared_startup_layout(&doc));
        let redo = doc.replay(&change.inverse).unwrap();
        assert!(layout.matches_shared_startup_layout(&doc));
        let undo = doc.replay(&redo.inverse).unwrap();
        assert!(!layout.matches_shared_startup_layout(&doc));
        doc.replay(&undo.inverse).unwrap();
    }
    for edit in [
        MixerEdit::RenameSubchannel {
            target: channels[1].id.clone(),
            name: "Mix".into(),
        },
        MixerEdit::SetChannelLevel {
            target: channels[1].id.clone(),
            level: -6.,
        },
        MixerEdit::SetChannelGates {
            target: channels[3].id.clone(),
            muted: Some(true),
            solo: None,
        },
        MixerEdit::SetSendAmount {
            target: channels[0].post[0].id.clone(),
            amount: 0.125,
        },
    ] {
        mix(&mut doc, edit);
        assert!(layout.matches_shared_startup_layout(&doc));
    }
}

#[test]
fn same_name_and_position_cannot_replace_an_idle_bus_during_preparation() {
    let mut doc = load(&with_buses("<channel><name>Idle</name></channel>"));
    let (score, plan) = doc.prepare_clips(false, Default::default()).unwrap();
    let layout = doc.prepare_shared_mixer_routing(&score, &plan).unwrap();
    let old = doc.mixer_snapshot().channels[1].id.clone();
    let removal = mix(
        &mut doc,
        MixerEdit::RemoveSubchannel {
            target: old.clone(),
        },
    );
    let addition = mix(&mut doc, MixerEdit::AddSubchannel {});
    let new = doc.mixer_snapshot().channels[1].id.clone();
    assert_ne!(new, old);
    let rename = mix(
        &mut doc,
        MixerEdit::RenameSubchannel {
            target: new,
            name: "Idle".into(),
        },
    );
    assert!(!layout.matches_shared_startup_layout(&doc));
    for change in [rename, addition, removal] {
        doc.replay(&change.inverse).unwrap();
    }
    assert!(layout.matches_shared_startup_layout(&doc));
}

#[test]
fn actual_destination_names_are_required_even_when_stock_accepts_a_bus_alias() {
    let doc = load(&nested().replace("<outChannel>FX Bus", "<outChannel>FX_Bus"));
    let (score, plan) = doc.prepare_clips(false, Default::default()).unwrap();
    assert!(doc.prepare_shared_mixer_routing(&score, &plan).is_err());
    assert!(
        doc.prepare_shared_cold_mixer_routing(&score, &plan)
            .is_err()
    );
    for input in [
        nested().replace("<outChannel>FX Bus", "<outChannel>Missing"),
        nested().replace(
            "<name>Spare</name><outChannel>Master",
            "<name>Spare</name><muted>true</muted><outChannel>Spare",
        ),
        nested().replace("<name>Spare</name>", "<name>FX_Bus</name>"),
    ] {
        let invalid = load(&input);
        let before = invalid.project().unwrap().save_xml();
        assert!(invalid.prepare_clips(false, Default::default()).is_err());
        assert_eq!(invalid.project().unwrap().save_xml(), before);
    }
}

#[test]
fn empty_buses_still_reserve_two_sites_each_and_leave_master_last() {
    use std::fmt::Write;
    let mut buses = String::new();
    for count in 1..=255 {
        write!(buses, "<channel><name>Bus{count}</name></channel>").unwrap();
        if count < 254 {
            continue;
        }
        let doc = load(&with_buses(&buses));
        let (score, plan) = doc.prepare_clips(false, Default::default()).unwrap();
        for result in [
            doc.prepare_shared_mixer_routing(&score, &plan),
            doc.prepare_shared_cold_mixer_routing(&score, &plan),
        ] {
            if count == 254 {
                let layout = result.unwrap();
                assert_eq!(layout.graph.strips.len(), 256);
                assert_eq!(layout.graph.strips[255].role, 2);
                assert!(layout.matches_shared_startup_layout(&doc));
            } else {
                assert!(result.is_err());
            }
        }
    }
}
