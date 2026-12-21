use blue_data::project::{
    CsdOptions, EffectEdit, LiveEdit, LiveMixerCandidate, MixerChannelKind, MixerEdit, MixerTap,
    ProjectDocument, ProjectOperation,
};
use std::collections::HashMap;

const PROJECT: &str = include_str!("../../../fixtures/automation-gain.blue");

fn fixture() -> String {
    PROJECT.replace(
        "<channel>\n      <name>Master</name>",
        "<channelList list=\"subChannels\"><channel><name>Warm Return</name>\
         <outChannel>Master</outChannel><level>-12</level></channel></channelList>\n\
         <channel><name>Master</name>",
    )
}

fn load(xml: &str, id: &str) -> ProjectDocument {
    let mut document = ProjectDocument::default();
    let report = document.load_xml(xml, "routing.blue", id);
    assert!(report.ok, "{report:?}");
    document
}

#[test]
fn routing_preserves_stock_score_meters_and_levels() {
    let document = load(&fixture(), "routing");
    let mut host = |_| panic!("test fixture needs no host");
    let plan = document
        .compile_playback_with_host(
            false,
            &HashMap::new(),
            CsdOptions {
                emit_metering: true,
            },
            &mut host,
        )
        .unwrap();
    let startup = document.prepare_live_mixer_routing(&plan).unwrap();
    assert!(startup.matches_plan(&plan));
    assert!(!startup.matches_plan(&document.to_realtime_engine_plan().unwrap()));
    assert!(plan.playback.meter_binding_map.is_some());
    assert!(!plan.playback.csd_text.contains("blueMixerRouteBegin"));
    assert_eq!(
        plan.playback.csd_text.split_once("<CsScore>").unwrap().1,
        startup.csd_text.split_once("<CsScore>").unwrap().1
    );
    assert_eq!(startup.graph.ingress_epoch, 1);
    assert_eq!(startup.post_site, 5);
    assert!(startup.csd_text.contains(";@blue-live-mixer-instr-v1"));
    assert!(startup.csd_text.contains("blueMixerColdRunner15"));
    assert_eq!(startup.graph.chains.len(), 512);
    assert!(startup.graph.chains.iter().all(Vec::is_empty));
    assert_eq!(
        startup
            .graph
            .strips
            .iter()
            .map(|strip| strip.output)
            .collect::<Vec<_>>(),
        [2, 2, u16::MAX]
    );
    assert_eq!(startup.graph.strips[1].level_db, -12.0);
    assert_eq!(
        startup.csd_text.matches(";@blue-live-mixer-site\n").count(),
        6
    );
    let body = startup.csd_text.split_once("instr BlueMixer").unwrap().1;
    assert!(!body.contains("ga_bluesub_Master_0\t+=\tga_bluemix_0_0"));
    let index = |text| body.find(text).unwrap_or_else(|| panic!("missing {text}"));
    assert!(index("blueMixerRouteBegin") < index("blueMixerRouteSeed 2, 1"));
    assert!(index("blueMixerRouteSeed 2, 1") < index("ga_bluemix_0_0 blueMixerRouteRead"));
    assert!(
        index("blueMixerRouteAdd kBlueRouteDestination, 0, ga_bluemix_0_0")
            < index("ga_bluesub_Warm_Return_0 blueMixerRouteRead")
    );
    assert!(
        index("bm_meter_rms_sub_Warm_Return_0")
            < index("blueMixerRouteAdd kBlueRouteDestination, 0, ga_bluesub_Warm_Return_0")
    );
    assert!(index("ga_bluesub_Master_1 *= ktempdb") < index("blueMixerCount 5"));
    assert!(index("blueMixerCount 5") < index("bm_meter_rms_sub_Master_0"));
    assert!(index("kBlueRouteRampAge = 0") < index("outc ga_bluesub_Master_0"));
    assert!(index("outc ga_bluesub_Master_0") < index("blueMixerEnd"));
}

#[test]
fn source_output_and_undo_preserve_the_slot_graph_and_allow_manual_levels() {
    let mut document = load(&fixture(), "routing");
    let plan = document.to_realtime_engine_plan().unwrap();
    let startup = document.prepare_live_mixer_routing(&plan).unwrap();
    let source = document
        .mixer_channel_id_at(MixerChannelKind::Source, Some(0))
        .unwrap();
    let destination = document
        .mixer_channel_id_at(MixerChannelKind::Submix, Some(0))
        .unwrap();
    let change = document
        .submit(ProjectOperation::Mixer(document.mixer_patch(
            MixerEdit::SetOutput {
                target: source.clone(),
                destination,
            },
        )))
        .unwrap()
        .unwrap();
    assert_eq!(change.inverse.live_edit(), Some(LiveEdit::MixerRouting));
    let mut expected = startup.graph.clone();
    expected.strips[0].output = 1;
    assert_eq!(
        document.live_mixer_routing_candidate(&startup).unwrap(),
        expected
    );
    assert!(document.prepare_live_mixer_routing(&plan).is_err());
    let redo = document.replay(&change.inverse).unwrap();
    assert_eq!(redo.inverse.live_edit(), Some(LiveEdit::MixerRouting));
    assert_eq!(
        document.live_mixer_routing_candidate(&startup).unwrap(),
        startup.graph
    );
    document.replay(&redo.inverse).unwrap();

    document
        .submit(ProjectOperation::Mixer(document.mixer_patch(
            MixerEdit::SetChannelLevel {
                target: source.clone(),
                level: -9.0,
            },
        )))
        .unwrap()
        .unwrap();
    expected.strips[0].level_db = -9.0;
    assert_eq!(
        document.live_mixer_routing_candidate(&startup).unwrap(),
        expected
    );
    document
        .submit(ProjectOperation::Mixer(document.mixer_patch(
            MixerEdit::SetChannelGates {
                target: source,
                muted: Some(true),
                solo: None,
            },
        )))
        .unwrap()
        .unwrap();
    expected.strips[0].gate = 0.0;
    assert_eq!(
        document.live_mixer_routing_candidate(&startup).unwrap(),
        expected
    );
    let reloaded = load(&fixture(), "different");
    assert!(reloaded.live_mixer_routing_candidate(&startup).is_err());
}

#[test]
fn unsupported_startup_uses_ordinary_playback() {
    let plain = load(PROJECT, "plain");
    let plan = plain.to_realtime_engine_plan().unwrap();
    assert!(plain.prepare_live_mixer_routing(&plan).is_err());
    assert!(plain.prepare_live_mixer_startup(&plan).is_ok());

    let fractional = load(&fixture().replacen("44100", "44100.5", 1), "fractional");
    let plan = fractional.to_realtime_engine_plan().unwrap();
    assert!(fractional.prepare_live_mixer_routing(&plan).is_err());

    let panning = load(
        &fixture().replace("<mixer>", "<mixer panningEnabled=\"true\">"),
        "panning",
    );
    let plan = panning.to_realtime_engine_plan().unwrap();
    assert!(panning.prepare_live_mixer_routing(&plan).is_err());
}

#[test]
fn manual_fader_reconciliation_survives_route_and_undo() {
    use blue_data::project::{AutomationEdit, LiveControlError};

    let xml = fixture().replacen(
        "<outChannel>Master</outChannel>",
        "<outChannel>Warm Return</outChannel>",
        1,
    );
    let mut doc = load(&xml, "routing");
    let plan = doc.to_realtime_engine_plan().unwrap();
    let startup = doc.prepare_live_mixer_routing(&plan).unwrap();
    assert_eq!(startup.graph.strips[0].output, 1);
    let source = doc
        .mixer_channel_id_at(MixerChannelKind::Source, Some(0))
        .unwrap();
    let master = doc
        .mixer_channel_id_at(MixerChannelKind::Master, None)
        .unwrap();
    let binding = plan
        .controls
        .iter()
        .find(|control| control.owner == source)
        .unwrap();
    let before_route = startup.live_state(&plan, &doc).unwrap();
    let route = doc
        .submit(ProjectOperation::Mixer(doc.mixer_patch(
            MixerEdit::SetOutput {
                target: source.clone(),
                destination: master.clone(),
            },
        )))
        .unwrap()
        .unwrap();
    assert_eq!(
        doc.live_mixer_routing_candidate(&startup).unwrap().strips[0].output,
        2
    );
    assert_eq!(
        plan.live_state(&doc).unwrap_err(),
        LiveControlError::BindingChanged
    );
    assert_eq!(
        startup
            .live_state(&doc.to_realtime_engine_plan().unwrap(), &doc)
            .unwrap_err(),
        LiveControlError::StaleDocument
    );

    let routed_xml = doc.project().unwrap().save_xml();
    let routed = startup.live_state(&plan, &doc).unwrap();
    let route_update = before_route.update_to(&routed).unwrap();
    assert!(route_update.values.is_empty());
    assert!(route_update.gates.is_none());
    assert_eq!(doc.project().unwrap().save_xml(), routed_xml);

    let change_level = |doc: &mut ProjectDocument, level| {
        doc.submit(ProjectOperation::Mixer(doc.mixer_patch(
            MixerEdit::SetChannelLevel {
                target: source.clone(),
                level,
            },
        )))
        .unwrap()
        .unwrap()
    };
    let fader = change_level(&mut doc, -9.0);
    let quieter = startup.live_state(&plan, &doc).unwrap();
    let edit = routed.update_to(&quieter).unwrap();
    assert!(edit.gates.is_none());
    let [value] = edit.values.as_slice() else {
        panic!("one fader write required")
    };
    assert_eq!((&value.channel, value.value), (&binding.channel, -9.0));

    doc.replay(&fader.inverse).unwrap();
    doc.replay(&route.inverse).unwrap();
    assert_eq!(
        doc.live_mixer_routing_candidate(&startup).unwrap(),
        startup.graph
    );
    let restored = startup.live_state(&plan, &doc).unwrap();
    change_level(&mut doc, -6.0);
    let edit = restored
        .update_to(&startup.live_state(&plan, &doc).unwrap())
        .unwrap();
    assert!(edit.gates.is_none());
    let [value] = edit.values.as_slice() else {
        panic!("one fader write required")
    };
    assert_eq!((&value.channel, value.value), (&binding.channel, -6.0));

    let mute = doc
        .submit(ProjectOperation::Mixer(doc.mixer_patch(
            MixerEdit::SetChannelGates {
                target: source,
                muted: Some(true),
                solo: None,
            },
        )))
        .unwrap()
        .unwrap();
    // The original output has been restored, so ordinary gates keep
    // their compiled signature and do not conflict with effect edits.
    startup.live_state(&plan, &doc).unwrap();
    doc.replay(&mute.inverse).unwrap();
    let layer = doc.automation_snapshot().layers[0].id.clone();
    let patch = doc.automation_patch(
        layer,
        AutomationEdit::Assign {
            owner: master,
            id: "study-gain".into(),
            enable: true,
        },
    );
    doc.submit(ProjectOperation::Automation(patch))
        .unwrap()
        .unwrap();
    assert_eq!(
        startup.live_state(&plan, &doc).unwrap_err(),
        LiveControlError::BindingChanged
    );
}

#[test]
fn routing_refuses_ambiguous_saved_destination_names() {
    let doc = load(
        &fixture().replace("<name>1</name>", "<name>Warm Return</name>"),
        "routing",
    );
    let plan = doc.to_realtime_engine_plan().unwrap();
    let failure = doc.prepare_live_mixer_routing(&plan).unwrap_err();
    assert!(
        failure
            .message
            .contains("ambiguous Mixer destination names")
    );
}

#[test]
fn one_startup_qualifies_routing_gain_and_faders_together() {
    let mut doc = load(&fixture(), "routing");
    let plan = doc.to_realtime_engine_plan().unwrap();
    let startup = doc.prepare_live_mixer_routing(&plan).unwrap();
    let same_plan_other_startup = doc.prepare_live_mixer_routing(&plan).unwrap();
    let other_plan = doc.to_realtime_engine_plan().unwrap();
    let source = doc
        .mixer_channel_id_at(MixerChannelKind::Source, Some(0))
        .unwrap();
    let return_id = doc
        .mixer_channel_id_at(MixerChannelKind::Submix, Some(0))
        .unwrap();
    let master = doc
        .mixer_channel_id_at(MixerChannelKind::Master, None)
        .unwrap();
    let submit = |doc: &mut ProjectDocument, edit| {
        doc.submit(ProjectOperation::Mixer(doc.mixer_patch(edit)))
            .unwrap()
            .unwrap()
    };
    let gain = |code: &str| MixerEdit::AddEffect {
        channel: master.clone(),
        tap: MixerTap::Post,
        edits: vec![EffectEdit::Definition {
            name: "Cold gain".into(),
            inputs: 2,
            outputs: 2,
            modern: true,
            code: code.into(),
            comments: String::new(),
        }],
    };
    submit(&mut doc, gain("aout1 = 0.25 * ain1\naout2 = 0.5 * ain2"));
    let installed = doc.mixer_snapshot().channels.last().unwrap().post[0]
        .id
        .clone();
    let mute = submit(
        &mut doc,
        MixerEdit::SetChannelGates {
            target: master.clone(),
            muted: Some(true),
            solo: None,
        },
    );
    let removal = submit(&mut doc, MixerEdit::RemoveEntry { target: installed });
    startup.live_state(&plan, &doc).unwrap();
    let removed = doc.live_mixer_routing_update(&startup).unwrap();
    assert_eq!(removed.effect(), &LiveMixerCandidate::default());
    assert_eq!(removed.graph().strips.last().unwrap().gate, 0.0);
    doc.replay(&removal.inverse).unwrap();
    doc.replay(&mute.inverse).unwrap();
    let route = submit(
        &mut doc,
        MixerEdit::SetOutput {
            target: source.clone(),
            destination: return_id,
        },
    );
    let before = startup.live_state(&plan, &doc).unwrap();
    let fader = submit(
        &mut doc,
        MixerEdit::SetChannelLevel {
            target: source,
            level: -4.0,
        },
    );
    let update = doc.live_mixer_routing_update(&startup).unwrap();
    assert!(update.matches_binding(&startup.binding()));
    assert!(!update.matches_binding(&same_plan_other_startup.binding()));
    assert!(update.matches_plan(&plan));
    assert!(!update.matches_plan(&other_plan));
    assert_eq!(update.revision(), doc.revision());
    assert_eq!(update.graph().strips[0].output, 1);
    assert_eq!(update.graph().strips[0].level_db, -4.0);
    let [installed] = update.effect().processors.as_slice() else {
        panic!("the joint update must contain its gain");
    };
    assert!(installed.enabled);
    assert_eq!(installed.lanes.map(|lane| lane.gain), [0.25, 0.5]);
    let manual = before
        .update_to(&startup.live_state(&plan, &doc).unwrap())
        .unwrap();
    assert!(manual.gates.is_none());
    assert_eq!(manual.values.len(), 1);
    assert_eq!(manual.values[0].value, -4.0);

    doc.replay(&fader.inverse).unwrap();
    doc.replay(&route.inverse).unwrap();
    let update = doc.live_mixer_routing_update(&startup).unwrap();
    assert_eq!(update.graph(), &startup.graph);
    assert_eq!(
        update.effect(),
        &LiveMixerCandidate {
            processors: vec![installed.clone()]
        }
    );
    let bypass = submit(
        &mut doc,
        MixerEdit::SetEntryEnabled {
            target: installed.key.clone(),
            enabled: false,
        },
    );
    let candidate = doc.live_mixer_routing_effect_candidate(&startup).unwrap();
    let [bypassed] = candidate.processors.as_slice() else {
        panic!("bypass must keep the gain owner");
    };
    assert_eq!(bypassed.key, installed.key);
    assert!(!bypassed.enabled);
    assert!(startup.live_state(&plan, &doc).is_ok());
    doc.replay(&bypass.inverse).unwrap();

    let second = submit(&mut doc, gain("aout1 = ain1\naout2 = ain2"));
    assert_eq!(
        doc.live_mixer_routing_update(&startup)
            .unwrap()
            .effect()
            .processors
            .len(),
        2
    );
    doc.replay(&second.inverse).unwrap();
    submit(
        &mut doc,
        MixerEdit::RemoveEntry {
            target: installed.key.clone(),
        },
    );
    assert_eq!(
        doc.live_mixer_routing_update(&startup).unwrap().effect(),
        &LiveMixerCandidate::default()
    );

    submit(&mut doc, gain("aout1 = ain1 * gkUnqualified\naout2 = ain2"));
    assert!(doc.live_mixer_routing_update(&startup).is_err());
    assert!(startup.live_state(&plan, &doc).is_err());
    assert!(startup.installed_controls(&plan, &doc).is_ok());
    assert!(startup.installed_controls(&other_plan, &doc).is_err());
}

#[test]
fn fixed_post_send_edits_keep_their_owner_chains_and_stock_fader_control() {
    let xml = include_str!("../../../fixtures/live-send-study.blue");
    let mut doc = load(xml, "route-sends");
    let plan = doc.to_realtime_engine_plan().unwrap();
    let startup = doc.prepare_live_mixer_routing(&plan).unwrap();
    let initial = &startup.graph;
    let [send, disabled] = initial.sends.as_slice() else {
        panic!("expected two Sends")
    };
    assert!(!disabled.enabled);
    assert!(initial.valid_fixed_layout());
    assert_eq!(initial.chains[1], [send.token]);
    assert_eq!(
        (send.destination, send.enabled, send.amount, send.gate),
        (1, true, 0.25, 1.0)
    );
    let (_, body) = startup.csd_text.split_once("instr BlueMixer").unwrap();
    assert!(body.contains("blueMixerRouteSend 1024"));
    assert!(body.contains("ga_bluemix_0_0 = ga_bluemix_0_0 * kMixGateState_1"));
    assert!(!body.contains("ga_bluesub_Room_0\t+="));
    let channels = doc.mixer_snapshot().channels;
    let source = &channels[0];
    let target = source.post[0].id.clone();
    let binding = source.post[0].send.as_ref().unwrap();
    let ordinary = plan.live_state(&doc).unwrap();
    assert!(
        ordinary
            .manual_preview(&target, &binding.parameter_id, 0.5)
            .is_ok()
    );
    let before = startup.live_state(&plan, &doc).unwrap();
    assert!(
        before
            .manual_preview(&target, &binding.parameter_id, 0.5)
            .is_err()
    );
    let submit = |doc: &mut ProjectDocument, edit| {
        let op = ProjectOperation::Mixer(doc.mixer_patch(edit));
        doc.submit(op).unwrap().unwrap()
    };

    let level = submit(
        &mut doc,
        MixerEdit::SetSendAmount {
            target: target.clone(),
            amount: 0.5,
        },
    );
    assert_eq!(level.inverse.live_edit(), Some(LiveEdit::MixerSendAmount));
    let louder = startup.live_state(&plan, &doc).unwrap();
    assert!(ordinary.update_to(&louder).unwrap().values.is_empty());
    assert!(before.update_to(&louder).unwrap().values.is_empty());
    let bypass = submit(
        &mut doc,
        MixerEdit::SetEntryEnabled {
            target: target.clone(),
            enabled: false,
        },
    );
    assert_eq!(bypass.inverse.live_edit(), Some(LiveEdit::MixerSendEnabled));
    let disabled = doc.live_mixer_routing_candidate(&startup).unwrap();
    assert_eq!(
        (disabled.sends[0].enabled, disabled.sends[0].gate),
        (false, 0.0)
    );
    assert_eq!(disabled.chains, initial.chains);
    let state = startup.live_state(&plan, &doc).unwrap();
    assert!(louder.update_to(&state).unwrap().values.is_empty());
    let redo = doc.replay(&bypass.inverse).unwrap();
    assert_eq!(redo.inverse.live_edit(), Some(LiveEdit::MixerSendEnabled));

    let retarget = submit(
        &mut doc,
        MixerEdit::SetSendDestination {
            target: target.clone(),
            destination: channels[2].id.clone(),
        },
    );
    assert_eq!(retarget.inverse.live_edit(), Some(LiveEdit::MixerRouting));
    let graph = doc.live_mixer_routing_candidate(&startup).unwrap();
    assert_eq!(graph.sends[0].destination, 2);
    assert_eq!(graph.sends[0].amount, 0.5);
    assert_eq!(graph.chains, initial.chains);
    let state = startup.live_state(&plan, &doc).unwrap();
    submit(
        &mut doc,
        MixerEdit::SetChannelLevel {
            target: source.id.clone(),
            level: -3.0,
        },
    );
    let after = startup.live_state(&plan, &doc).unwrap();
    assert_eq!(state.update_to(&after).unwrap().values[0].value, -3.0);

    submit(&mut doc, MixerEdit::RemoveEntry { target });
    assert!(doc.live_mixer_routing_candidate(&startup).is_err());
}

#[test]
fn fixed_routes_reject_pre_sends_and_feedback_even_when_the_send_is_off() {
    let xml = include_str!("../../../fixtures/live-send-study.blue");
    let pre = xml.replace(
        "<effectsChain bin=\"pre\"/>\n        <effectsChain bin=\"post\">",
        "<effectsChain bin=\"pre\">",
    );
    let doc = load(&pre, "pre-sends");
    let plan = doc.to_realtime_engine_plan().unwrap();
    assert!(doc.prepare_live_mixer_routing(&plan).is_err());

    let doc = load(xml, "send-validation");
    let plan = doc.to_realtime_engine_plan().unwrap();
    let startup = doc.prepare_live_mixer_routing(&plan).unwrap();
    // Make Return 1's disabled Send point to Return 2, which outputs to Return 1.
    let mut cycle = startup.graph;
    assert!(!cycle.sends[1].enabled);
    cycle.sends[1].destination = 2;
    assert!(!cycle.valid_fixed_layout());
}

#[test]
fn independent_bsb_control_and_send_keep_ordinary_playback() {
    let xml = include_str!("../../../fixtures/live-send-study.blue");
    let mixer = xml
        .split_once("<mixer>")
        .unwrap()
        .1
        .split_once("</mixer>")
        .unwrap()
        .0;
    let bsb = include_str!("../../../fixtures/bsb-controls.blue").replacen(
        "<score>",
        &format!("<mixer>{mixer}</mixer><score>"),
        1,
    );
    let doc = load(&bsb, "builder-and-send");
    let plan = doc.to_realtime_engine_plan().unwrap();
    assert!(doc.prepare_live_mixer_routing(&plan).is_err());
    assert!(doc.prepare_live_mixer_startup(&plan).is_err());
    let probe = |id: &str, value| {
        let binding = plan
            .controls
            .iter()
            .find(|binding| binding.parameter_id == id)
            .unwrap();
        assert_eq!(
            plan.live_state(&doc)
                .unwrap()
                .manual_preview(&binding.owner, id, value)
                .unwrap()
                .value,
            value
        );
    };
    probe("gain-id", 0.5);
    let send = &doc.mixer_snapshot().channels[0].post[0];
    probe(&send.send.as_ref().unwrap().parameter_id, 0.5);
}
