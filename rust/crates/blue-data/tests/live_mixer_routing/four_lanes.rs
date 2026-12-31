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
    assert!(doc.prepare_live_mixer_routing(&plan).is_err());
    let fresh = doc
        .prepare_live_mixer_routing(&doc.to_realtime_engine_plan().unwrap())
        .unwrap();
    assert!(!fresh.matches_plan(&plan));
    startup.live_state(&plan, &doc).unwrap();
    startup.installed_controls(&plan, &doc).unwrap();
    let rack = doc.live_mixer_routing_effect_candidate(&startup).unwrap();
    assert_eq!(&rack, fresh.initial());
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

#[test]
fn reopened_master_post_binds_every_stock_owner_once_and_preserves_their_keys() {
    let mut original = ordinary();
    insert(&mut original, MixerTap::Post, GAINS);
    insert(
        &mut original,
        MixerTap::Post,
        &GAINS.replace("-0.25", "0.125"),
    );
    let xml = original.project().unwrap().checked_save_xml().unwrap();
    let mut doc = load(&xml, "saved-four");
    let plan = doc
        .compile_playback_with_host(
            false,
            &HashMap::new(),
            CsdOptions {
                emit_metering: true,
            },
            &mut |_| panic!("no host calls"),
        )
        .unwrap();
    assert!(doc.prepare_live_mixer_startup(&plan).is_err());
    assert!(doc.prepare_dynamic_mixer_routing(&plan).is_err());
    assert!(doc.prepare_cold_mixer_routing(&plan).is_err());
    let startup = doc.prepare_live_mixer_routing(&plan).unwrap();
    assert!(startup.matches_plan(&plan));
    assert!(!startup.is_dynamic());
    assert!(original.live_mixer_routing_update(&startup).is_err());
    let base = startup.initial();
    let [first, second] = base.processors.as_slice() else {
        panic!()
    };
    assert_ne!(first.key, second.key);
    assert_ne!(first.stateful, second.stateful);
    assert!(base.matches_processor_layout(4, Some((44100, 64))));
    assert!(!base.matches_processor_layout(2, Some((44100, 64))));
    let csd = &startup.csd_text;
    assert!(csd.contains(";@blue-live-mixer-site 0 1\n"));
    assert_eq!(csd.matches("blueWarm:Opcode[] init 2\n").count(), 1);
    let wet = "aMixWet1, aMixWet2, aMixWet3, aMixWet4";
    let bus = "ga_bluesub_Master_0, ga_bluesub_Master_1, ga_bluesub_Master_2, ga_bluesub_Master_3";
    for id in 0..2 {
        let create = format!("blueWarm[{id}] create opcoderef(\"blueEffect{id}\")");
        let init = format!(
            "{wet} init blueWarm[{id}], aBlueWarmZero, aBlueWarmZero, aBlueWarmZero, aBlueWarmZero"
        );
        assert_eq!(csd.matches(&create).count(), 1);
        assert_eq!(csd.matches(&init).count(), 1);
        let call = format!(" = blueEffect{id}({bus})");
        assert!(plan.playback.csd_text.contains(&call));
        assert!(!csd.contains(&call));
    }
    assert_eq!(
        csd.matches(&format!("{wet} perf blueWarm[kMixEntry], {bus}"))
            .count(),
        1
    );
    assert!(!csd.contains("blueMixerWarmStage"));
    assert!(!plan.playback.csd_text.contains("blueWarm"));
    let check = |doc: &ProjectDocument| {
        assert_eq!(
            doc.live_mixer_routing_update(&startup).unwrap().effect(),
            base
        );
        startup.live_state(&plan, doc).unwrap();
    };
    check(&doc);
    let added = insert(&mut doc, MixerTap::Post, GAINS);
    let extended = doc.live_mixer_routing_effect_candidate(&startup).unwrap();
    assert_eq!(&extended.processors[..2], base.processors.as_slice());
    assert_ne!(extended.processors[2].key, first.key);
    startup.installed_controls(&plan, &doc).unwrap();
    doc.replay(&added.inverse).unwrap();
    check(&doc);

    let bypass = mix(
        &mut doc,
        MixerEdit::SetEntryEnabled {
            target: first.key.clone(),
            enabled: false,
        },
    );
    let gated = doc.live_mixer_routing_effect_candidate(&startup).unwrap();
    assert!(!gated.processors[0].enabled);
    assert!(gated.processors[0].matches_owner(first));
    assert_eq!(&gated.processors[1], second);
    assert!(
        doc.prepare_live_mixer_routing(&doc.to_realtime_engine_plan().unwrap())
            .is_err()
    );
    doc.replay(&bypass.inverse).unwrap();
    check(&doc);
    let removed = mix(
        &mut doc,
        MixerEdit::RemoveEntry {
            target: first.key.clone(),
        },
    );
    assert_eq!(
        doc.live_mixer_routing_effect_candidate(&startup)
            .unwrap()
            .processors,
        base.processors[1..]
    );
    doc.replay(&removed.inverse).unwrap();
    check(&doc);
    let changed = mix(
        &mut doc,
        MixerEdit::EditEffect {
            target: first.key.clone(),
            edits: vec![definition(&GAINS.replace("0.75", "0.5"))],
        },
    );
    assert!(doc.live_mixer_routing_update(&startup).is_err());
    assert!(startup.installed_controls(&plan, &doc).is_err());
    doc.replay(&changed.inverse).unwrap();
    check(&doc);
    assert_eq!(doc.project().unwrap().checked_save_xml().unwrap(), xml);
}

#[test]
fn swapped_stock_calls_or_startup_slots_do_not_identify_the_compiled_owners() {
    let mut source = ordinary();
    insert(&mut source, MixerTap::Post, GAINS);
    insert(
        &mut source,
        MixerTap::Post,
        &GAINS.replace("-0.25", "0.125"),
    );
    let plan = source.to_realtime_engine_plan().unwrap();
    let mut forged = source.prepare_live_mixer_routing(&plan).unwrap();
    forged.csd_text = forged
        .csd_text
        .replace("opcoderef(\"blueEffect1\")", "opcoderef(\"blueEffect0\")");
    assert!(!forged.matches_plan(&plan));
    assert!(forged.live_state(&plan, &source).is_err());
    for (from, to) in [
        ("ain4 * -0.25", "ain4 * -0.75"),
        ("aBlueWet1_3 = blueEffect1", "aBlueWet1_3 = blueEffect0"),
    ] {
        let mut stale = plan.clone();
        stale.playback.csd_text = stale.playback.csd_text.replace(from, to);
        assert_ne!(stale.playback.csd_text, plan.playback.csd_text);
        assert!(source.prepare_live_mixer_routing(&stale).is_err());
    }
}

#[test]
fn an_unqualified_second_saved_program_never_leaves_a_partial_startup() {
    for code in [
        GAINS.replace("ain3", "ain2"),
        format!("{GAINS}\naExtra = 0"),
        format!("{GAINS} ; ignored\raExtra = 0"),
    ] {
        let mut doc = ordinary();
        insert(&mut doc, MixerTap::Post, GAINS);
        insert(&mut doc, MixerTap::Post, &code);
        let plan = doc.to_realtime_engine_plan().unwrap();
        assert!(doc.prepare_live_mixer_routing(&plan).is_err());
        assert!(plan.running_state(&doc).is_ok());
    }
}

fn reject_changed_body(suffix: &str) {
    let mut original = ordinary();
    insert(&mut original, MixerTap::Post, GAINS);
    let xml = original.project().unwrap().checked_save_xml().unwrap().replacen(
        "</bsbObject>",
        r#"<bsbObject type="blue.orchestra.blueSynthBuilder.BSBTextField" uniqueId="extra"><objectName>extra</objectName><value>extra&#10;aout1 = 0</value></bsbObject></bsbObject>"#,
        1,
    );
    let mut doc = load(&xml, "gain-with-text");
    let plan = doc.to_realtime_engine_plan().unwrap();
    let startup = doc.prepare_live_mixer_routing(&plan).unwrap();
    let changed = mix(
        &mut doc,
        MixerEdit::EditEffect {
            target: startup.initial().processors[0].key.clone(),
            edits: vec![definition(&format!("{GAINS} ; {suffix}"))],
        },
    );
    let fresh = doc.to_realtime_engine_plan().unwrap();
    assert!(fresh.playback.csd_text.contains("aout1 = 0"));
    assert!(doc.prepare_live_mixer_routing(&fresh).is_err());
    assert!(doc.live_mixer_routing_update(&startup).is_err());
    assert!(startup.installed_controls(&plan, &doc).is_err());
    doc.replay(&changed.inverse).unwrap();
    assert_eq!(
        doc.live_mixer_routing_update(&startup).unwrap().effect(),
        startup.initial()
    );
}

#[test]
fn a_widget_cannot_change_the_compiled_gain_through_a_comment() {
    reject_changed_body("<extra>");
}

#[test]
fn a_bare_carriage_return_cannot_hide_an_assignment_in_a_comment() {
    reject_changed_body("ignored\raout1 = 0");
}
