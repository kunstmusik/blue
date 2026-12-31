mod four_lanes;

use blue_data::project::{
    ArrangementEdit, CsdOptions, EffectEdit, LiveEdit, LiveMixerCandidate, LiveMixerRoutingGraph,
    MixerChannelKind, MixerEdit, MixerTap, ProjectChange, ProjectDocument, ProjectOperation,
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

/// Strips 0 to 2 are instrument channels, then "Warm Return", "Bus" and Master.
/// The two added instruments share a default name, and the first sends to Bus.
fn three_voices() -> ProjectDocument {
    let xml = fixture().replace(
        "<outChannel>Master</outChannel><level>-12</level></channel></channelList>",
        "<outChannel>Master</outChannel><level>-12</level></channel>\
         <channel><name>Bus</name><outChannel>Master</outChannel></channel></channelList>",
    );
    let mut document = load(&xml, "routing");
    arrange(&mut document, ArrangementEdit::Add {});
    arrange(&mut document, ArrangementEdit::Add {});
    let channel = source(&document, 0);
    let destination = document
        .mixer_channel_id_at(MixerChannelKind::Submix, Some(1))
        .unwrap();
    mix(
        &mut document,
        MixerEdit::AddSend {
            channel,
            tap: MixerTap::Post,
            destination,
        },
    );
    document
}

fn arrange(document: &mut ProjectDocument, edit: ArrangementEdit) -> ProjectChange {
    let op = ProjectOperation::Arrangement(document.arrangement_patch(edit));
    let change = document.submit(op).unwrap().unwrap();
    assert_eq!(change.inverse.live_edit(), Some(LiveEdit::Compiled));
    change
}

fn mix(document: &mut ProjectDocument, edit: MixerEdit) -> ProjectChange {
    let op = ProjectOperation::Mixer(document.mixer_patch(edit));
    document.submit(op).unwrap().unwrap()
}

fn source(document: &ProjectDocument, index: usize) -> String {
    document
        .mixer_channel_id_at(MixerChannelKind::Source, Some(index))
        .unwrap()
}

fn gates(
    document: &mut ProjectDocument,
    target: String,
    muted: Option<bool>,
    solo: Option<bool>,
) -> ProjectChange {
    let edit = MixerEdit::SetChannelGates {
        target,
        muted,
        solo,
    };
    mix(document, edit)
}

fn remove_first(document: &mut ProjectDocument) -> ProjectChange {
    let target = document.instrument_targets()[0].id.clone();
    arrange(document, ArrangementEdit::Remove { target })
}

fn open_gates(graph: &LiveMixerRoutingGraph) -> Vec<f64> {
    let strips = graph.strips.iter().map(|strip| strip.gate);
    strips
        .chain(graph.sends.iter().map(|send| send.gate))
        .collect()
}

#[test]
fn instruments_with_one_default_name_keep_live_routing() {
    let document = three_voices();
    let plan = document.to_realtime_engine_plan().unwrap();
    let startup = document.prepare_live_mixer_routing(&plan).unwrap();
    assert_eq!(startup.graph.strips.len(), 6);
    assert_eq!(startup.graph.sends[0].destination, 4);
}

#[test]
fn a_departed_strip_keeps_its_last_gate_output_and_sends() {
    // The host publishes a route, or has only committed the revision.
    for publishes in [true, false] {
        let mut document = three_voices();
        let plan = document.to_realtime_engine_plan().unwrap();
        let startup = document.prepare_live_mixer_routing(&plan).unwrap();
        let heard = |document: &ProjectDocument| {
            if publishes {
                document.live_mixer_routing_candidate(&startup).unwrap();
            } else {
                plan.running_state(document).unwrap();
            }
        };
        let first = source(&document, 0);
        let destination = document
            .mixer_channel_id_at(MixerChannelKind::Submix, Some(0))
            .unwrap();
        let send = document.mixer_snapshot().channels[0].post[0].id.clone();
        gates(&mut document, first.clone(), Some(true), None);
        heard(&document);
        mix(
            &mut document,
            MixerEdit::SetOutput {
                target: first,
                destination,
            },
        );
        heard(&document);
        mix(
            &mut document,
            MixerEdit::SetSendAmount {
                target: send.clone(),
                amount: 0.5,
            },
        );
        heard(&document);
        mix(
            &mut document,
            MixerEdit::SetEntryEnabled {
                target: send,
                enabled: false,
            },
        );
        heard(&document);
        let mut expected = startup.graph.clone();
        expected.strips[0].gate = 0.0;
        expected.strips[0].output = 3;
        expected.sends[0].amount = 0.5;
        expected.sends[0].enabled = false;
        expected.sends[0].gate = 0.0;

        let removal = remove_first(&mut document);
        assert_eq!(
            document.live_mixer_routing_candidate(&startup).unwrap(),
            expected,
            "{publishes}"
        );
        // The second voice's channel is now the first one.
        let second = source(&document, 0);
        let muting = gates(&mut document, second, Some(true), None);
        expected.strips[1].gate = 0.0;
        assert_eq!(
            document.live_mixer_routing_candidate(&startup).unwrap(),
            expected,
            "{publishes}"
        );
        startup.installed_controls(&plan, &document).unwrap();

        // Undo gives the strip back to its channel.
        document.replay(&muting.inverse).unwrap();
        document.replay(&removal.inverse).unwrap();
        let first = source(&document, 0);
        gates(&mut document, first, Some(false), None);
        expected.strips[0].gate = 1.0;
        expected.strips[1].gate = 1.0;
        assert_eq!(
            document.live_mixer_routing_candidate(&startup).unwrap(),
            expected,
            "{publishes}"
        );
    }
}

#[test]
fn a_departed_solo_stops_counting_in_a_routed_pass() {
    for solo_at_play in [true, false] {
        let mut document = three_voices();
        let first = source(&document, 0);
        if solo_at_play {
            gates(&mut document, first.clone(), None, Some(true));
        }
        let plan = document.to_realtime_engine_plan().unwrap();
        let startup = document.prepare_live_mixer_routing(&plan).unwrap();
        gates(&mut document, first, None, Some(!solo_at_play));
        document.live_mixer_routing_candidate(&startup).unwrap();
        remove_first(&mut document);
        let graph = document.live_mixer_routing_candidate(&startup).unwrap();
        assert_eq!(open_gates(&graph), [1.0; 7], "{solo_at_play}");
    }
}

#[test]
fn a_departed_solo_stops_counting_in_a_fixed_pass() {
    for solo_at_play in [true, false] {
        let mut document = three_voices();
        let first = source(&document, 0);
        if solo_at_play {
            gates(&mut document, first.clone(), None, Some(true));
        }
        let plan = document.to_realtime_engine_plan().unwrap();
        let bindings = plan.playback.mixer_gate_bindings.as_ref().unwrap();
        let outputs: Vec<_> = bindings
            .gates
            .iter()
            .filter(|gate| gate.locator.route == "output" && gate.locator.channel_ordinal > 0)
            .map(|gate| gate.ordinal)
            .collect();
        let mut sounding: Vec<_> = bindings.gates.iter().map(|gate| gate.initial).collect();
        let mut state = plan.live_state(&document).unwrap();
        let mut follow = |document: &ProjectDocument, sounding: &mut Vec<u8>| {
            let next = plan.running_state(document).unwrap();
            let (update, held) = state.advance_to(&next).unwrap();
            state = held;
            if let Some(gates) = update.gates {
                *sounding = gates;
            }
        };
        gates(&mut document, first, None, Some(!solo_at_play));
        follow(&document, &mut sounding);
        remove_first(&mut document);
        follow(&document, &mut sounding);
        // Both other voices, both returns and Master.
        let open: Vec<_> = outputs.iter().map(|&ordinal| sounding[ordinal]).collect();
        assert_eq!(open, [1; 5], "{solo_at_play}");
    }
}

#[test]
fn a_renamed_instrument_leaves_routing_to_the_compiled_names() {
    let mut document = three_voices();
    let plan = document.to_realtime_engine_plan().unwrap();
    let startup = document.prepare_live_mixer_routing(&plan).unwrap();
    let mut expected = startup.graph.clone();
    let targets = document.instrument_targets();
    // Onto a submix name, then onto another channel's name.
    for (target, name, strip) in [(1, "Bus", 1), (2, "Bus", 2)] {
        let rename = ArrangementEdit::Rename {
            target: targets[target].id.clone(),
            name: name.into(),
        };
        let op = ProjectOperation::Arrangement(document.arrangement_patch(rename));
        document.submit(op).unwrap().unwrap();
        let channel = source(&document, strip);
        gates(&mut document, channel, Some(true), None);
        expected.strips[strip].gate = 0.0;
        assert_eq!(
            document.live_mixer_routing_candidate(&startup).unwrap(),
            expected
        );
        startup.live_state(&plan, &document).unwrap();
    }
}

#[test]
fn a_new_instrument_has_no_strip_and_a_change_to_it_waits() {
    let mut document = three_voices();
    let plan = document.to_realtime_engine_plan().unwrap();
    let startup = document.prepare_live_mixer_routing(&plan).unwrap();
    arrange(&mut document, ArrangementEdit::Add {});
    assert_eq!(
        document.live_mixer_routing_candidate(&startup).unwrap(),
        startup.graph
    );
    let added = source(&document, 3);
    let destination = document
        .mixer_channel_id_at(MixerChannelKind::Submix, Some(0))
        .unwrap();
    for edit in [
        MixerEdit::SetOutput {
            target: added.clone(),
            destination: destination.clone(),
        },
        MixerEdit::AddSend {
            channel: added.clone(),
            tap: MixerTap::Post,
            destination,
        },
        MixerEdit::SetChannelLevel {
            target: added.clone(),
            level: -6.0,
        },
        MixerEdit::SetChannelGates {
            target: added.clone(),
            muted: Some(true),
            solo: None,
        },
    ] {
        let before = startup.installed_controls(&plan, &document).unwrap();
        mix(&mut document, edit);
        let after = startup.installed_controls(&plan, &document).unwrap();
        assert!(before.update_to(&after).unwrap().deferred.is_some());
        assert_eq!(
            document.live_mixer_routing_candidate(&startup).unwrap(),
            startup.graph
        );
    }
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
fn only_destination_names_must_be_unique() {
    let twice = "</channel><channel><name>Warm Return</name>\
                 <outChannel>Master</outChannel></channel></channelList>";
    let doc = load(
        &fixture().replace("</channel></channelList>", twice),
        "routing",
    );
    let failure = doc.to_realtime_engine_plan().unwrap_err();
    assert!(failure.message.contains("Ambiguous mixer bus name"));
    // A source is never a destination, so it may share a submix's name.
    let doc = load(
        &fixture().replace("<name>1</name>", "<name>Warm Return</name>"),
        "routing",
    );
    let plan = doc.to_realtime_engine_plan().unwrap();
    let startup = doc.prepare_live_mixer_routing(&plan).unwrap();
    assert_eq!(startup.graph.strips[0].output, 2);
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
        &LiveMixerCandidate::from(vec![installed.clone()])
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
    // The unqualified chain is never published. The last one that was stays,
    // so that routes can still change.
    assert_eq!(
        doc.live_mixer_routing_update(&startup).unwrap().effect(),
        &LiveMixerCandidate::default()
    );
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

    // A removed Send stays as last heard until the next Play.
    let heard = doc.live_mixer_routing_candidate(&startup).unwrap();
    submit(&mut doc, MixerEdit::RemoveEntry { target });
    let removed = doc.live_mixer_routing_candidate(&startup).unwrap();
    assert_eq!(removed, heard);
}

#[test]
fn fixed_routes_admit_a_source_pre_send_and_reject_disabled_feedback() {
    let xml = include_str!("../../../fixtures/live-send-study.blue");
    let pre = xml.replace(
        "<effectsChain bin=\"pre\"/>\n        <effectsChain bin=\"post\">",
        "<effectsChain bin=\"pre\">",
    );
    let doc = load(&pre, "pre-sends");
    let plan = doc.to_realtime_engine_plan().unwrap();
    assert_eq!(
        doc.prepare_live_mixer_routing(&plan).unwrap().graph.chains[0],
        [1024]
    );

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

#[test]
fn two_taps_keep_distinct_owners_across_moves_and_undo() {
    let xml = include_str!("../../../fixtures/live-two-tap.blue");
    let mut doc = load(xml, "two-tap");
    let plan = doc.to_realtime_engine_plan().unwrap();
    let fixed = doc.prepare_live_mixer_startup(&plan).unwrap();
    assert_eq!(
        fixed
            .csd_text
            .matches("ga_bluesub_Room_0\t+=\tga_bluemix_0_0 * kMixSendGain")
            .count(),
        2
    );
    assert!(!fixed.csd_text.contains("blueMixerRouteSend"));
    let startup = doc.prepare_live_mixer_routing(&plan).unwrap();
    let initial = &startup.graph;
    assert!(initial.valid_fixed_layout());
    assert_eq!(initial.chains[0], [1024]);
    assert_eq!(initial.chains[1], [1025]);
    assert_eq!(initial.chains[3], [1026]);
    assert!(!initial.sends[2].enabled);
    let mut invalid = initial.clone();
    invalid.chains.swap(2, 3);
    assert!(!invalid.valid_fixed_layout());
    let (_, body) = startup.csd_text.split_once("instr BlueMixer").unwrap();
    let (_, from_pre) = body.split_once("blueMixerRouteSend 1024").unwrap();
    let (between, _) = from_pre.split_once("blueMixerRouteSend 1025").unwrap();
    assert!(between.contains("ga_bluemix_0_0 *= ktempdb"));
    assert!(!body.contains("ga_bluesub_Room_0\t+="));
    let source = &doc.mixer_snapshot().channels[0];
    let pre = &source.pre[0];
    let post = &source.post[0];
    let parameter = &pre.send.as_ref().unwrap().parameter_id;
    assert_eq!(startup.send_token(&pre.id), Some(1024));
    assert_eq!(startup.send_token(&post.id), Some(1025));
    let before = startup.live_state(&plan, &doc).unwrap();
    assert_eq!(before.send_preview(&pre.id, parameter, 0.7).unwrap(), 0.7);
    assert!(before.manual_preview(&pre.id, parameter, 0.7).is_err());
    assert!(before.send_preview(&post.id, parameter, 0.7).is_err());
    let op = doc.mixer_patch(MixerEdit::MoveEntry {
        target: pre.id.clone(),
        tap: MixerTap::Post,
        index: 0,
    });
    let moved = doc.submit(ProjectOperation::Mixer(op)).unwrap().unwrap();
    assert_eq!(
        &doc.live_mixer_routing_candidate(&startup).unwrap(),
        initial
    );
    let during = startup.installed_controls(&plan, &doc).unwrap();
    assert!(during.send_preview(&pre.id, parameter, 0.7).is_err());
    assert!(during.manual_preview(&pre.id, parameter, 0.7).is_err());
    assert!(
        during
            .send_preview(&post.id, &post.send.as_ref().unwrap().parameter_id, 0.6)
            .is_ok()
    );
    doc.replay(&moved.inverse).unwrap();
    let restored = startup.live_state(&plan, &doc).unwrap();
    assert_eq!(restored.send_preview(&pre.id, parameter, 0.7).unwrap(), 0.7);
}

#[test]
fn a_replacement_on_the_same_tap_waits_and_undo_restores_preview_authority() {
    let xml = include_str!("../../../fixtures/live-two-tap.blue");
    let mut doc = load(xml, "replace");
    let plan = doc.to_realtime_engine_plan().unwrap();
    let startup = doc.prepare_live_mixer_routing(&plan).unwrap();
    let channels = doc.mixer_snapshot().channels;
    let pre = &channels[0].pre[0];
    let submit = |doc: &mut ProjectDocument, edit| {
        let op = ProjectOperation::Mixer(doc.mixer_patch(edit));
        doc.submit(op).unwrap().unwrap()
    };
    let amount = |value| MixerEdit::SetSendAmount {
        target: pre.id.clone(),
        amount: value,
    };
    submit(&mut doc, amount(0.65));
    let heard = doc.live_mixer_routing_candidate(&startup).unwrap();
    assert_eq!(heard.sends[0].amount, 0.65);
    assert_eq!(heard.sends[1].amount, 0.25);
    let saved = doc.project().unwrap().save_xml();
    let removed = submit(
        &mut doc,
        MixerEdit::RemoveEntry {
            target: pre.id.clone(),
        },
    );
    let added = submit(
        &mut doc,
        MixerEdit::AddSend {
            channel: channels[0].id.clone(),
            tap: MixerTap::Pre,
            destination: channels[1].id.clone(),
        },
    );
    let replacement = &doc.mixer_snapshot().channels[0].pre[0];
    assert_ne!(replacement.id, pre.id);
    assert_eq!(startup.send_token(&replacement.id), None);
    let state = startup.installed_controls(&plan, &doc).unwrap();
    let parameter = &replacement.send.as_ref().unwrap().parameter_id;
    assert!(state.send_preview(&replacement.id, parameter, 0.8).is_err());
    assert!(
        state
            .manual_preview(&replacement.id, parameter, 0.8)
            .is_err()
    );
    assert_eq!(doc.live_mixer_routing_candidate(&startup).unwrap(), heard);
    doc.replay(&added.inverse).unwrap();
    let redo = doc.replay(&removed.inverse).unwrap();
    assert_eq!(doc.project().unwrap().save_xml(), saved);
    assert_eq!(doc.mixer_snapshot().channels[0].pre[0].id, pre.id);
    let state = startup.live_state(&plan, &doc).unwrap();
    assert_eq!(
        state
            .send_preview(&pre.id, &pre.send.as_ref().unwrap().parameter_id, 0.8)
            .unwrap(),
        0.8
    );
    submit(&mut doc, amount(0.3));
    assert!(doc.replay(&redo.inverse).is_err());
    assert_eq!(
        doc.live_mixer_routing_candidate(&startup).unwrap().sends[0].amount,
        0.3
    );
}

#[test]
fn pre_sends_outside_the_fixed_source_profile_keep_ordinary_playback() {
    let xml = include_str!("../../../fixtures/live-two-tap.blue");
    let send =
        "<send><sendChannel>Room</sendChannel><level>0.5</level><enabled>true</enabled></send>";
    let automated = send.replace("</send>",r#"<parameter name="Send Amount" uniqueId="autopre" min="0" max="1" value="0.5" bdresolution="-1" automationEnabled="true"/></send>"#);
    for input in [
        xml.replace(send, &format!("{send}{send}{send}")),
        xml.replace(send, &format!("{send}{automated}")),
        xml.replace(send, &automated),
        xml.replace(
            "<level>-12</level>",
            &format!(r#"<level>-12</level><effectsChain bin="pre">{send}</effectsChain>"#),
        ),
    ] {
        assert_ne!(input, xml);
        let doc = load(&input, "unsupported");
        let plan = doc.to_realtime_engine_plan().unwrap();
        assert!(doc.prepare_live_mixer_routing(&plan).is_err());
        assert!(doc.prepare_live_mixer_startup(&plan).is_err());
    }
}

#[test]
fn disabled_pre_keeps_its_token_when_post_sends_are_reordered() {
    let xml = include_str!("../../../fixtures/live-two-tap.blue")
        .replacen(
            "<enabled>true</enabled></send>",
            "<enabled>false</enabled></send>",
            1,
        )
        .replacen(
            "<effectsChain bin=\"post\">",
            r#"<effectsChain bin="post">
          <send><sendChannel>Room</sendChannel><level>0.75</level><enabled>true</enabled></send>"#,
            1,
        );
    let mut doc = load(&xml, "tap-order");
    let plan = doc.to_realtime_engine_plan().unwrap();
    let startup = doc.prepare_live_mixer_routing(&plan).unwrap();
    let graph = &startup.graph;
    assert_eq!(graph.chains[0], [1024]);
    assert_eq!(graph.chains[1], [1025, 1026]);
    assert_eq!(graph.sends[0].gate, 0.);
    assert_eq!(graph.sends[1].gate, 1.);
    let source = &doc.mixer_snapshot().channels[0];
    let submit = |doc: &mut ProjectDocument, edit| {
        let op = ProjectOperation::Mixer(doc.mixer_patch(edit));
        doc.submit(op).unwrap().unwrap()
    };
    submit(
        &mut doc,
        MixerEdit::MoveEntry {
            target: source.post[1].id.clone(),
            tap: MixerTap::Post,
            index: 0,
        },
    );
    assert_eq!(
        doc.mixer_snapshot().channels[0].post[0].id,
        source.post[1].id
    );
    submit(
        &mut doc,
        MixerEdit::SetSendAmount {
            target: source.post[1].id.clone(),
            amount: 0.6,
        },
    );
    submit(
        &mut doc,
        MixerEdit::SetEntryEnabled {
            target: source.pre[0].id.clone(),
            enabled: true,
        },
    );
    let current = doc.live_mixer_routing_candidate(&startup).unwrap();
    assert_eq!(current.chains, graph.chains);
    assert_eq!(current.sends[0].gate, 1.);
    assert_eq!(current.sends[1].amount, 0.75);
    assert_eq!(current.sends[2].amount, 0.6);
}

#[test]
fn paired_pre_sends_keep_tokens_and_writers_across_reorder_and_undo() {
    let xml = include_str!("../../../fixtures/live-two-tap.blue").replacen(
        "</send>",
        "</send><send><sendChannel>Delay</sendChannel><level>0.375</level><enabled>true</enabled></send>",
        1,
    );
    let mut doc = load(&xml, "paired");
    let saved = doc.project().unwrap().save_xml();
    let plan = doc.to_realtime_engine_plan().unwrap();
    let startup = doc.prepare_live_mixer_routing(&plan).unwrap();
    let graph = &startup.graph;
    assert!(graph.valid_fixed_layout());
    assert_eq!(graph.chains[0], [1024, 1025]);
    assert_eq!(graph.chains[1], [1026]);
    assert_eq!(graph.chains[3], [1027]);
    let mut malformed = graph.clone();
    malformed.chains[1].clear();
    malformed.chains[0].push(1026);
    assert!(!malformed.valid_fixed_layout());

    let (_, body) = startup.csd_text.split_once("instr BlueMixer").unwrap();
    let (_, first) = body.split_once("blueMixerRouteSend 1024").unwrap();
    let (between, second) = first.split_once("blueMixerRouteSend 1025").unwrap();
    assert!(!between.contains("ga_bluemix_0_0 *= ktempdb"));
    let (after, _) = second.split_once("blueMixerRouteSend 1026").unwrap();
    assert!(after.contains("ga_bluemix_0_0 *= ktempdb"));
    assert!(!body.contains("ga_bluesub_Delay_0\t+="));

    let source = &doc.mixer_snapshot().channels[0];
    let first = &source.pre[0];
    let second = &source.pre[1];
    assert_eq!(startup.send_token(&first.id), Some(1024));
    assert_eq!(startup.send_token(&second.id), Some(1025));
    let moved = mix(
        &mut doc,
        MixerEdit::MoveEntry {
            target: second.id.clone(),
            tap: MixerTap::Pre,
            index: 0,
        },
    );
    assert_eq!(doc.mixer_snapshot().channels[0].pre[0].id, second.id);
    let state = startup.live_state(&plan, &doc).unwrap();
    let parameter = &second.send.as_ref().unwrap().parameter_id;
    assert!(state.send_preview(&first.id, parameter, 0.6).is_err());
    assert_eq!(state.send_preview(&second.id, parameter, 0.6).unwrap(), 0.6);
    let changed = mix(
        &mut doc,
        MixerEdit::SetSendAmount {
            target: second.id.clone(),
            amount: 0.625,
        },
    );
    let mut expected = graph.clone();
    expected.sends[1].amount = 0.625;
    assert_eq!(
        doc.live_mixer_routing_candidate(&startup).unwrap(),
        expected
    );
    doc.replay(&changed.inverse).unwrap();
    doc.replay(&moved.inverse).unwrap();
    assert_eq!(doc.live_mixer_routing_candidate(&startup).unwrap(), *graph);
    assert_eq!(doc.project().unwrap().save_xml(), saved);
}

#[test]
fn resolving_a_removed_send_restores_the_confirmed_solo_path_and_fences_a_changed_base() {
    let xml = include_str!("../../../fixtures/live-two-tap.blue").replacen(
        "</send>",
        "</send><send><sendChannel>Delay</sendChannel><level>0.375</level><enabled>true</enabled></send>",
        1,
    );
    let mut doc = load(&xml, "paired-solo");
    let plan = doc.to_realtime_engine_plan().unwrap();
    let startup = doc.prepare_live_mixer_routing(&plan).unwrap();
    let channels = doc.mixer_snapshot().channels;
    let target = &channels[0].pre[1].id;
    mix(
        &mut doc,
        MixerEdit::SetSendDestination {
            target: target.clone(),
            destination: channels[1].id.clone(),
        },
    );
    mix(
        &mut doc,
        MixerEdit::SetEntryEnabled {
            target: target.clone(),
            enabled: false,
        },
    );
    let refused = doc.live_mixer_routing_candidate(&startup).unwrap();
    mix(
        &mut doc,
        MixerEdit::RemoveEntry {
            target: target.clone(),
        },
    );
    mix(
        &mut doc,
        MixerEdit::SetChannelGates {
            target: channels[2].id.clone(),
            muted: None,
            solo: Some(true),
        },
    );
    let mut update = doc.live_mixer_routing_update(&startup).unwrap();
    update
        .resolve_retained_routes(&startup.graph, startup.strip_mutes())
        .unwrap();
    assert_eq!(update.graph().sends[1], startup.graph.sends[1]);
    assert_eq!(update.graph().sends[0].gate, 0.);
    assert_eq!(update.graph().sends[2].gate, 0.);
    assert_eq!(update.graph().strips[1].gate, 1.);
    let checked = update.graph().clone();
    update
        .resolve_retained_routes(&startup.graph, startup.strip_mutes())
        .unwrap();
    assert!(
        update
            .resolve_retained_routes(&refused, startup.strip_mutes())
            .is_err()
    );
    assert_eq!(update.graph(), &checked);
}

#[test]
fn deferred_strip_output_does_not_restore_a_refused_route_through_a_send() {
    let mut doc = load(
        include_str!("../../../fixtures/live-two-tap.blue"),
        "deferred-output",
    );
    let plan = doc.to_realtime_engine_plan().unwrap();
    let startup = doc.prepare_live_mixer_routing(&plan).unwrap();
    let channels = doc.mixer_snapshot().channels;
    mix(&mut doc, MixerEdit::AddSubchannel {});
    let added = doc
        .mixer_channel_id_at(MixerChannelKind::Submix, Some(2))
        .unwrap();
    let output = |destination| MixerEdit::SetOutput {
        target: channels[0].id.clone(),
        destination,
    };
    mix(&mut doc, output(channels[2].id.clone()));
    // Projecting a destination doesn't mean the worker accepted it.
    let refused = doc.live_mixer_routing_candidate(&startup).unwrap();
    assert_ne!(refused.strips[0].output, startup.graph.strips[0].output);
    mix(&mut doc, output(added));
    mix(
        &mut doc,
        MixerEdit::SetSendAmount {
            target: channels[0].pre[0].id.clone(),
            amount: 0.375,
        },
    );
    let mut update = doc.live_mixer_routing_update(&startup).unwrap();
    update
        .resolve_retained_routes(&startup.graph, startup.strip_mutes())
        .unwrap();
    assert_eq!(
        update.graph().strips[0].output,
        startup.graph.strips[0].output
    );
    assert_eq!(update.graph().sends[0].amount, 0.375);
    assert!(
        update
            .resolve_retained_routes(&refused, startup.strip_mutes())
            .is_err()
    );
}

#[test]
fn removing_a_strip_after_refusal_keeps_mute_and_releases_solo_exclusion() {
    for muted in [true, false] {
        let mut doc = three_voices();
        let first = source(&doc, 0);
        let second = source(&doc, 1);
        if muted {
            gates(&mut doc, first.clone(), Some(true), None);
        }
        gates(&mut doc, second.clone(), None, Some(true));
        let plan = doc.to_realtime_engine_plan().unwrap();
        let startup = doc.prepare_live_mixer_routing(&plan).unwrap();
        assert_eq!(startup.graph.strips[0].gate, 0.);
        gates(&mut doc, first, Some(!muted), None);
        let refused = doc.live_mixer_routing_update(&startup).unwrap();
        assert_ne!(refused.strip_mutes()[0], muted);
        remove_first(&mut doc);
        gates(&mut doc, second, None, Some(false));
        let mut update = doc.live_mixer_routing_update(&startup).unwrap();
        update
            .resolve_retained_routes(&startup.graph, startup.strip_mutes())
            .unwrap();
        assert_eq!(update.strip_mutes()[0], muted);
        assert_eq!(update.graph().strips[0].gate, if muted { 0. } else { 1. });
        assert_eq!(update.graph().sends[0].gate, update.graph().strips[0].gate);
    }
}

mod dynamic_automation;
mod dynamic_controls;
mod fallback;
mod ordered_retirement;
