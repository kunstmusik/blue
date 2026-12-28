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
    assert_eq!(body.matches("blueMixerCount").count(), 1);
    assert!(body.contains("kMixCount blueMixerCount 5"));
    for lane in 0..4 {
        let signal = lane + 1;
        assert!(body.contains(&format!(
            "gaBlueMixerColdIn{signal}_15 = ga_bluesub_Master_{lane}"
        )));
        assert!(body.contains(&format!("aMixWet{signal} = gaBlueMixerColdOut{signal}_15")));
        assert!(body.contains(&format!(
            "ga_bluesub_Master_{lane} += (aMixWet{signal} - ga_bluesub_Master_{lane}) * aMixGain"
        )));
    }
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
fn wider_output_rejects_mismatched_widths_even_when_bypassed() {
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
    for (inputs, outputs) in [(2, 2), (2, 4), (4, 2), (4, 5), (5, 4)] {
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
        let rejected = doc.live_mixer_routing_update(&startup).unwrap_err();
        assert!(rejected.message.contains("4 inputs and 4 outputs"));
        let target = doc.mixer_snapshot().channels.last().unwrap().post[0]
            .id
            .clone();
        let bypass = mix(
            &mut doc,
            MixerEdit::SetEntryEnabled {
                target,
                enabled: false,
            },
        );
        assert!(doc.live_mixer_routing_effect_candidate(&startup).is_err());
        assert!(doc.live_mixer_routing_gates(&startup).is_err());
        assert_eq!(
            plan.running_state(&doc).is_ok(),
            stock.running_state(&doc).is_ok()
        );
        assert!(startup.installed_controls(&plan, &doc).is_err());
        let target = doc.mixer_snapshot().channels.last().unwrap().post[0]
            .id
            .clone();
        let correction = mix(
            &mut doc,
            MixerEdit::EditEffect {
                target: target.clone(),
                edits: vec![definition(GAINS)],
            },
        );
        let corrected = doc.live_mixer_routing_effect_candidate(&startup).unwrap();
        assert_eq!(corrected.processors[0].key, target);
        assert!(!corrected.processors[0].enabled);
        doc.replay(&correction.inverse).unwrap();
        assert!(doc.live_mixer_routing_update(&startup).is_err());
        doc.replay(&bypass.inverse).unwrap();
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
        let error = doc.live_mixer_routing_update(&startup).unwrap_err();
        assert!(error.message.contains("layout or processor bindings"));
        assert!(!error.message.contains("4 inputs"));
        doc.replay(&change.inverse).unwrap();
        assert_eq!(
            doc.live_mixer_routing_candidate(&startup).unwrap(),
            startup.graph
        );
    }
}

const GAINS: &str = "aout4 = ain4 * -0.25\naout3 = ain3\naout1 = 0.5 * ain1\naout2 = ain2 * 0.75";

fn definition(code: &str) -> EffectEdit {
    EffectEdit::Definition {
        name: "Gain".into(),
        inputs: 4,
        outputs: 4,
        modern: true,
        code: code.into(),
        comments: String::new(),
    }
}

fn insert(doc: &mut ProjectDocument, tap: MixerTap, code: &str) -> ProjectChange {
    let channel = doc
        .mixer_channel_id_at(MixerChannelKind::Master, None)
        .unwrap();
    mix(
        doc,
        MixerEdit::AddEffect {
            channel,
            tap,
            edits: vec![definition(code)],
        },
    )
}

#[test]
fn four_independent_gains_follow_master_post_order_bypass_and_undo() {
    let mut doc = ordinary();
    let plan = doc.to_realtime_engine_plan().unwrap();
    let startup = doc.prepare_live_mixer_routing(&plan).unwrap();
    let clock = startup.cold_delay_layout();
    assert_eq!(clock, Some((44100, 64)));
    let first = insert(&mut doc, MixerTap::Post, GAINS);
    assert!(
        doc.prepare_live_mixer_routing(&doc.to_realtime_engine_plan().unwrap())
            .is_err()
    );
    startup.live_state(&plan, &doc).unwrap();
    startup.installed_controls(&plan, &doc).unwrap();
    let rack = doc.live_mixer_routing_effect_candidate(&startup).unwrap();
    assert!(rack.matches_processor_layout(4, clock));
    assert!(!rack.matches_delay_layout(clock));
    assert!(!rack.matches_processor_layout(4, Some((44100, 128))));
    let processor = &rack.processors[0];
    assert_eq!(processor.output_channels(), 4);
    let (_, body) = processor.cold_definition().unwrap();
    assert_eq!(
        body,
        ";@blue-live-mixer-instr-v1\n;@blue-live-mixer-body\n\
        gaBlueMixerColdOut1 = gaBlueMixerColdIn1 * 0.5\n\
        gaBlueMixerColdOut2 = gaBlueMixerColdIn2 * 0.75\n\
        gaBlueMixerColdOut3 = gaBlueMixerColdIn3 * 1\n\
        gaBlueMixerColdOut4 = gaBlueMixerColdIn4 * -0.25\n"
    );
    let mut forged = rack.clone();
    forged.processors[0].lanes[1].gain = 0.125;
    assert!(!forged.matches_processor_layout(4, clock));
    assert!(forged.processors[0].cold_definition().is_none());
    forged.processors[0].stateful = None;
    assert!(!forged.matches_processor_layout(4, clock));

    let second = insert(&mut doc, MixerTap::Post, GAINS);
    let both = doc.live_mixer_routing_effect_candidate(&startup).unwrap();
    assert_eq!(both.processors.len(), 2);
    assert_eq!(both.processors[0], *processor);
    assert_ne!(processor.key, both.processors[1].key);
    let bypass = mix(
        &mut doc,
        MixerEdit::SetEntryEnabled {
            target: processor.key.clone(),
            enabled: false,
        },
    );
    let gated = doc.live_mixer_routing_effect_candidate(&startup).unwrap();
    assert!(!gated.processors[0].enabled);
    assert!(gated.preserves_stateful_owners(&both));
    assert_eq!(gated.processors[1], both.processors[1]);
    doc.replay(&bypass.inverse).unwrap();
    doc.replay(&second.inverse).unwrap();
    assert_eq!(
        doc.live_mixer_routing_effect_candidate(&startup).unwrap(),
        rack
    );
    let redo = doc.replay(&first.inverse).unwrap();
    assert!(
        doc.live_mixer_routing_effect_candidate(&startup)
            .unwrap()
            .processors
            .is_empty()
    );
    doc.replay(&redo.inverse).unwrap();
    assert_eq!(
        doc.live_mixer_routing_effect_candidate(&startup).unwrap(),
        rack
    );
}

#[test]
fn only_complete_independent_post_assignments_can_enter_the_running_rack() {
    let mut doc = ordinary();
    let plan = doc.to_realtime_engine_plan().unwrap();
    let startup = doc.prepare_live_mixer_routing(&plan).unwrap();
    let pre = insert(&mut doc, MixerTap::Pre, GAINS);
    assert!(doc.live_mixer_routing_update(&startup).is_err());
    doc.replay(&pre.inverse).unwrap();
    insert(&mut doc, MixerTap::Post, GAINS);
    let rack = doc.live_mixer_routing_effect_candidate(&startup).unwrap();
    for code in [
        GAINS.replace("aout3 = ain3", ""),
        GAINS.replace("aout3 = ain3", "aout4 = ain4"),
        GAINS.replace("ain3", "ain2"),
        GAINS.replace("ain3", "ain3 + ain1"),
        GAINS.replace("ain3", "ain3 * NaN"),
        GAINS.replace("ain3", "ain3 * 17"),
        format!("{GAINS}\naout1 = ain1"),
    ] {
        let invalid = insert(&mut doc, MixerTap::Post, &code);
        assert!(doc.live_mixer_routing_update(&startup).is_err());
        assert!(startup.live_state(&plan, &doc).is_err());
        assert!(startup.installed_controls(&plan, &doc).is_err());
        doc.replay(&invalid.inverse).unwrap();
        assert_eq!(
            doc.live_mixer_routing_effect_candidate(&startup).unwrap(),
            rack
        );
    }
    let target = rack.processors[0].key.clone();
    let change = mix(
        &mut doc,
        MixerEdit::EditEffect {
            target,
            edits: vec![definition(&GAINS.replace("-0.25", "0.125"))],
        },
    );
    let mut candidate = doc.live_mixer_routing_update(&startup).unwrap();
    assert!(candidate.retain_unavailable_effects(rack.processors.iter()));
    assert!(candidate.retain_effect());
    doc.replay(&change.inverse).unwrap();
    assert_eq!(
        doc.live_mixer_routing_effect_candidate(&startup).unwrap(),
        rack
    );
}
