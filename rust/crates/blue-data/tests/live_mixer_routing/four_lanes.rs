use super::*;

fn ordinary() -> ProjectDocument {
    let xml = fixture()
        .replace("<channels>2</channels>", "<channels>4</channels>")
        .replace(
            "blueMixerOut aTone, aTone * 0.5",
            "blueMixerOut aTone, aTone * 0.5, aTone * 0.25, aTone * -0.5",
        );
    load(&xml, "four-lanes")
}

#[test]
fn all_lanes_reach_the_stock_gate_meter_and_terminal_master() {
    let doc = ordinary();
    let mut plan = doc
        .compile_playback_with_host(
            false,
            &HashMap::new(),
            CsdOptions {
                emit_metering: true,
            },
            &mut |_| panic!("no host calls"),
        )
        .unwrap();
    let startup = doc.prepare_live_mixer_routing(&plan).unwrap();
    assert_eq!(startup.output_channels(), 4);
    assert!(!startup.is_dynamic());
    assert!(startup.matches_plan(&plan));
    assert_eq!(plan.playback.meter_binding_map.as_ref().unwrap().nchnls, 4);
    assert!(
        startup
            .csd_text
            .contains(";@blue-live-mixer-routing-v1 4\n")
    );
    assert_eq!(
        plan.playback.csd_text.split_once("<CsScore>").unwrap().1,
        startup.csd_text.split_once("<CsScore>").unwrap().1
    );
    let body = startup.csd_text.split_once("instr BlueMixer").unwrap().1;
    assert!(!body.contains("blueMixerCount"));
    let index = |text: &str| body.find(text).unwrap_or_else(|| panic!("missing {text}"));
    let out = index(
        "outc ga_bluesub_Master_0, ga_bluesub_Master_1, ga_bluesub_Master_2, ga_bluesub_Master_3",
    );
    for lane in 0..4 {
        let read = index(&format!(
            "ga_bluemix_0_{lane} blueMixerRouteRead kBlueRouteSlot, {lane}"
        ));
        let gate = index(&format!(
            "ga_bluemix_0_{lane} = ga_bluemix_0_{lane} * kMixGateState_0"
        ));
        let meter = index(&format!("bm_meter_rms_0_{lane}"));
        let add = index(&format!(
            "blueMixerRouteAdd kBlueRouteDestination, {lane}, ga_bluemix_0_{lane}"
        ));
        assert!(
            index(&format!(
                "blueMixerRouteSeed 0, {lane}, ga_bluemix_0_{lane}"
            )) < read
        );
        assert!(read < gate && gate < meter && meter < add);
        let master = index(&format!("bm_meter_rms_sub_Master_{lane}"));
        let smooth = index(&format!(
            "ga_bluesub_Master_{lane} += kBlueRouteOffset{lane}"
        ));
        assert!(add < master && master < smooth && smooth < out);
    }
    assert!(out < index("blueMixerEnd"));
    plan.playback.meter_binding_map.as_mut().unwrap().nchnls = 2;
    assert!(!startup.matches_plan(&plan));
    assert!(doc.prepare_live_mixer_routing(&plan).is_err());
}

#[test]
fn fixed_output_and_gates_reverse_on_the_same_four_lane_pass() {
    let mut doc = ordinary();
    let plan = doc.to_realtime_engine_plan().unwrap();
    let startup = doc.prepare_live_mixer_routing(&plan).unwrap();
    startup.live_state(&plan, &doc).unwrap();
    let target = source(&doc, 0);
    let destination = doc
        .mixer_channel_id_at(MixerChannelKind::Submix, Some(0))
        .unwrap();
    let route = mix(
        &mut doc,
        MixerEdit::SetOutput {
            target: target.clone(),
            destination,
        },
    );
    let mut expected = startup.graph.clone();
    expected.strips[0].output = 1;
    assert_eq!(
        doc.live_mixer_routing_update(&startup).unwrap().graph(),
        &expected
    );
    let mute = gates(&mut doc, target, Some(true), None);
    assert_eq!(
        doc.live_mixer_routing_update(&startup)
            .unwrap()
            .graph()
            .strips[0]
            .gate,
        0.
    );
    doc.replay(&mute.inverse).unwrap();
    assert_eq!(
        doc.live_mixer_routing_candidate(&startup).unwrap(),
        expected
    );
    doc.replay(&route.inverse).unwrap();
    assert_eq!(
        doc.live_mixer_routing_candidate(&startup).unwrap(),
        startup.graph
    );
}

#[test]
fn wider_output_never_falls_back_to_stereo_or_adopts_a_processor() {
    let mut doc = ordinary();
    let plan = doc.to_realtime_engine_plan().unwrap();
    let stock = doc.to_realtime_engine_plan().unwrap();
    assert!(doc.prepare_live_mixer_startup(&plan).is_err());
    assert!(doc.prepare_dynamic_mixer_routing(&plan).is_err());
    assert!(doc.prepare_cold_mixer_routing(&plan).is_err());
    let startup = doc.prepare_live_mixer_routing(&plan).unwrap();
    let master = doc
        .mixer_channel_id_at(MixerChannelKind::Master, None)
        .unwrap();
    for (inputs, outputs) in [(2, 2), (2, 4), (4, 2), (4, 4)] {
        let code = (1..=outputs)
            .map(|n| format!("aout{n} = ain{}", n.min(inputs)))
            .collect::<Vec<_>>()
            .join("\n");
        let insert = mix(
            &mut doc,
            MixerEdit::AddEffect {
                channel: master.clone(),
                tap: MixerTap::Post,
                edits: vec![EffectEdit::Definition {
                    name: "Gain".into(),
                    inputs,
                    outputs,
                    modern: true,
                    code,
                    comments: String::new(),
                }],
            },
        );
        assert!(doc.live_mixer_routing_update(&startup).is_err());
        assert!(doc.live_mixer_routing_effect_candidate(&startup).is_err());
        assert!(doc.live_mixer_routing_gates(&startup).is_err());
        assert_eq!(
            plan.running_state(&doc).is_ok(),
            stock.running_state(&doc).is_ok()
        );
        assert!(startup.installed_controls(&plan, &doc).is_err());
        doc.replay(&insert.inverse).unwrap();
        assert_eq!(
            doc.live_mixer_routing_candidate(&startup).unwrap(),
            startup.graph
        );
    }
    for edit in [
        MixerEdit::AddSubchannel {},
        MixerEdit::SetPanningEnabled { enabled: true },
    ] {
        let change = mix(&mut doc, edit);
        assert!(doc.live_mixer_routing_update(&startup).is_err());
        doc.replay(&change.inverse).unwrap();
        assert_eq!(
            doc.live_mixer_routing_candidate(&startup).unwrap(),
            startup.graph
        );
    }
}
