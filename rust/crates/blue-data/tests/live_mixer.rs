mod cold_gain;
mod delay;
mod private_gain;
use blue_data::project::{
    CsdOptions, EffectEdit, LiveEdit, LiveMixerCandidate, LiveMixerProcessor, MixerChannelKind,
    MixerEdit, MixerTap, ProjectChange, ProjectDocument, ProjectOperation,
};
use std::collections::HashMap;

const PROJECT: &str = include_str!("../../../fixtures/automation-gain.blue");
const GAIN: &str = "aout1 = ain1 * 0.123456789012345\naout2 = 0.5 * ain2 ; right";

fn load(input: &str, id: &str) -> ProjectDocument {
    let mut document = ProjectDocument::default();
    let report = document.load_xml(input, "test.blue", id);
    assert!(report.ok, "{report:?}");
    document
}

fn edit(document: &mut ProjectDocument, edit: MixerEdit) -> ProjectChange {
    document
        .submit(ProjectOperation::Mixer(document.mixer_patch(edit)))
        .unwrap()
        .unwrap()
}

fn add(document: &mut ProjectDocument, tap: MixerTap, code: &str) -> ProjectChange {
    let channel = document
        .mixer_channel_id_at(MixerChannelKind::Master, None)
        .unwrap();
    edit(
        document,
        MixerEdit::AddEffect {
            channel,
            tap,
            edits: vec![EffectEdit::Definition {
                name: "Stereo attenuation".into(),
                inputs: 2,
                outputs: 2,
                modern: true,
                code: code.into(),
                comments: String::new(),
            }],
        },
    )
}

fn gain(projected: LiveMixerCandidate) -> LiveMixerProcessor {
    assert_eq!(projected.processors.len(), 1);
    projected.processors.into_iter().next().unwrap()
}

#[test]
fn startup_preserves_stock_score_and_controls_and_dispatches_at_master_post() {
    let document = load(PROJECT, "mixer");
    let mut host = |_| panic!("the fixture does not need a score host");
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
    let original = plan.playback.csd_text.clone();
    assert!(plan.playback.meter_binding_map.is_some());
    let before = document.project().unwrap().save_xml();
    let startup = document.prepare_live_mixer_startup(&plan).unwrap();
    assert!(startup.matches_plan(&plan.clone()));
    assert!(!startup.matches_plan(&document.to_realtime_engine_plan().unwrap()));
    let stock_score = original.split_once("<CsScore>").unwrap().1;
    let live_score = startup.csd_text.split_once("<CsScore>").unwrap().1;
    assert_eq!(stock_score, live_score);
    assert_eq!(plan.playback.csd_text, original);
    assert_eq!(document.project().unwrap().save_xml(), before);
    assert!(!original.contains(";@blue-live-mixer-"));
    assert!(
        !document
            .to_disk_csd()
            .unwrap()
            .contains(";@blue-live-mixer-")
    );
    assert_eq!((startup.site_count, startup.post_site), (4, 3));
    assert_eq!(
        startup.csd_text.matches(";@blue-live-mixer-site\n").count(),
        startup.site_count
    );
    let body = startup.csd_text.split_once("instr BlueMixer").unwrap().1;
    let index = |text| body.find(text).unwrap_or_else(|| panic!("missing {text}"));
    assert!(index("blueMixerBind") < index("kMixGateStep init"));
    assert!(index("ga_bluesub_Master_1 *= ktempdb") < index("kMixCount blueMixerCount 3"));
    assert!(
        index("kMixCount blueMixerCount 3")
            < index("ga_bluesub_Master_0 = ga_bluesub_Master_0 * kMixGateState_1")
    );
    assert!(index("outc ga_bluesub_Master_0") < index("blueMixerEnd"));
    assert_eq!(
        document.live_mixer_candidate(&startup).unwrap(),
        LiveMixerCandidate::default()
    );
}

#[test]
fn insert_bypass_remove_and_history_preserve_the_gain_owner() {
    let mut document = load(PROJECT, "mixer");
    let plan = document.to_realtime_engine_plan().unwrap();
    let startup = document.prepare_live_mixer_startup(&plan).unwrap();
    let added = add(&mut document, MixerTap::Post, GAIN);
    assert_eq!(added.inverse.live_edit(), Some(LiveEdit::MixerEffects));
    let original = gain(document.live_mixer_candidate(&startup).unwrap());
    assert_eq!(
        original.lanes.map(|lane| lane.gain),
        [0.123456789012345, 0.5]
    );
    assert!(original.enabled);
    let (_, source) = original.cold_definition().unwrap();
    assert!(source.contains("gaBlueMixerColdOut1 = gaBlueMixerColdIn1 * 0.123456789012345"));
    assert!(source.contains("gaBlueMixerColdOut2 = gaBlueMixerColdIn2 * 0.5"));
    assert!(
        document
            .to_disk_csd()
            .unwrap()
            .contains("opcode blueEffect0")
    );
    assert!(document.prepare_live_mixer_startup(&plan).is_err());

    let bypassed = edit(
        &mut document,
        MixerEdit::SetEntryEnabled {
            target: original.key.clone(),
            enabled: false,
        },
    );
    assert_eq!(bypassed.inverse.live_edit(), Some(LiveEdit::Bypass));
    let bypass = gain(document.live_mixer_candidate(&startup).unwrap());
    assert!(!bypass.enabled);
    assert_eq!((&bypass.key, bypass.lanes), (&original.key, original.lanes));

    let removed = edit(
        &mut document,
        MixerEdit::RemoveEntry {
            target: original.key.clone(),
        },
    );
    assert_eq!(removed.inverse.live_edit(), Some(LiveEdit::MixerEffects));
    assert_eq!(
        document.live_mixer_candidate(&startup).unwrap(),
        LiveMixerCandidate::default()
    );
    let removal_redo = document.replay(&removed.inverse).unwrap();
    assert_eq!(
        gain(document.live_mixer_candidate(&startup).unwrap()),
        bypass
    );
    document.replay(&bypassed.inverse).unwrap();
    assert_eq!(
        gain(document.live_mixer_candidate(&startup).unwrap()),
        original
    );

    let mut branch = load(PROJECT, "another");
    assert!(branch.live_mixer_candidate(&startup).is_err());
    assert!(branch.prepare_live_mixer_startup(&plan).is_err());
    branch.load_xml("<bad/>", "bad.blue", "mixer");
    assert!(branch.live_mixer_candidate(&startup).is_err());
    assert_eq!(
        removal_redo.inverse.live_edit(),
        Some(LiveEdit::MixerEffects)
    );
}

#[test]
fn applying_code_after_adding_an_empty_effect_can_be_adopted_and_undone() {
    let mut document = load(PROJECT, "mixer");
    let plan = document.to_realtime_engine_plan().unwrap();
    let startup = document.prepare_live_mixer_startup(&plan).unwrap();
    add(&mut document, MixerTap::Post, "");
    assert!(document.live_mixer_candidate(&startup).is_err());
    let key = document.mixer_snapshot().channels[1].post[0].id.clone();
    let change = edit(
        &mut document,
        MixerEdit::EditEffect {
            target: key.clone(),
            edits: vec![EffectEdit::Definition {
                name: "Modified gain".into(),
                inputs: 2,
                outputs: 2,
                modern: false,
                code: GAIN.into(),
                comments: String::new(),
            }],
        },
    );
    assert_eq!(change.inverse.live_edit(), Some(LiveEdit::MixerEffects));
    assert_eq!(
        gain(document.live_mixer_candidate(&startup).unwrap()).key,
        key
    );
    let redo = document.replay(&change.inverse).unwrap();
    assert_eq!(redo.inverse.live_edit(), Some(LiveEdit::MixerEffects));
    assert!(document.live_mixer_candidate(&startup).is_err());
    let undo = document.replay(&redo.inverse).unwrap();
    assert_eq!(undo.inverse.live_edit(), Some(LiveEdit::MixerEffects));
    assert_eq!(
        gain(document.live_mixer_candidate(&startup).unwrap()).key,
        key
    );
}

#[test]
fn stereo_sum_and_difference_have_the_same_startup_and_cold_lanes() {
    use blue_data::project::LiveMixerInput;
    let mut doc = load(PROJECT, "stereo");
    add(
        &mut doc,
        MixerTap::Post,
        "aout1 = (ain1 + ain2) * 0.5\naout2 = 0.5 * (ain1-ain2)",
    );
    let plan = doc.to_realtime_engine_plan().unwrap();
    let startup = doc.prepare_live_mixer_startup(&plan).unwrap();
    let processor = gain(doc.live_mixer_candidate(&startup).unwrap());
    assert_eq!(
        processor.lanes.map(|lane| lane.input),
        [LiveMixerInput::Sum, LiveMixerInput::LeftMinusRight]
    );
    assert!(startup.csd_text.contains("(aLeft + aRight) * 0.5"));
    assert!(
        processor
            .cold_definition()
            .unwrap()
            .1
            .contains("(gaBlueMixerColdIn1 - gaBlueMixerColdIn2) * 0.5")
    );
}

#[test]
fn unsupported_shapes_and_unrelated_dependencies_remain_deferred() {
    for code in [
        "aout1 = ain1 + ain2 * 0.5\naout2 = ain2",
        "aout1 = ain1 - (ain2 * 0.5)\naout2 = ain2",
        "aout1 = (ain1 - ain2) * gkAmount\naout2 = ain2",
        "aout1 = (ain1 + ain2 + ain2) * 0.5\naout2 = ain2",
        "aout1 = ain1 * gkVolume\naout2 = ain2",
        "aout1 = ain1\naout1 = ain2",
        "aout1 = ain1\naout2 = ain2 * 1e999",
        "aout1 = ain1\naout2 = ain2\nprint 1",
    ] {
        let mut document = load(PROJECT, "mixer");
        let plan = document.to_realtime_engine_plan().unwrap();
        let startup = document.prepare_live_mixer_startup(&plan).unwrap();
        add(&mut document, MixerTap::Post, code);
        assert!(
            document
                .live_mixer_candidate(&startup)
                .unwrap_err()
                .message
                .contains("lane format")
        );
    }

    // An insertion reports its routing intent for the dynamic profile.
    // This fixed profile still accepts only the Master Post processor.
    let mut document = load(PROJECT, "mixer");
    let plan = document.to_realtime_engine_plan().unwrap();
    let startup = document.prepare_live_mixer_startup(&plan).unwrap();
    let unrelated = add(&mut document, MixerTap::Pre, GAIN);
    add(&mut document, MixerTap::Post, GAIN);
    assert_eq!(
        document
            .live_mixer_candidate(&startup)
            .unwrap()
            .processors
            .len(),
        1
    );
    let nonempty = document.to_realtime_engine_plan().unwrap();
    assert!(document.prepare_live_mixer_startup(&nonempty).is_err());
    assert_eq!(
        unrelated.inverse.live_edit(),
        Some(LiveEdit::MixerStructure)
    );

    let panning = PROJECT.replace("<mixer>", "<mixer panningEnabled=\"true\">");
    let document = load(&panning, "mixer");
    let plan = document.to_realtime_engine_plan().unwrap();
    assert!(document.prepare_live_mixer_startup(&plan).is_err());
}

#[test]
fn controls_do_not_block_removal_and_unqualified_rates_stay_ordinary() {
    for rate in ["999", "44100.5", "1000001"] {
        let mut xml = PROJECT.to_owned();
        xml = xml.replacen("44100", rate, 1);
        let doc = load(&xml, "rate");
        let plan = doc.to_realtime_engine_plan().unwrap();
        assert!(doc.prepare_live_mixer_startup(&plan).is_err());
    }
    let mut doc = load(PROJECT, "fader");
    let plan = doc.to_realtime_engine_plan().unwrap();
    let startup = doc.prepare_live_mixer_startup(&plan).unwrap();
    add(&mut doc, MixerTap::Post, GAIN);
    let target = doc
        .mixer_channel_id_at(MixerChannelKind::Master, None)
        .unwrap();
    edit(
        &mut doc,
        MixerEdit::SetChannelLevel {
            target: target.clone(),
            level: -12.,
        },
    );
    edit(
        &mut doc,
        MixerEdit::SetChannelGates {
            target,
            muted: Some(true),
            solo: None,
        },
    );
    let key = gain(doc.live_mixer_candidate(&startup).unwrap()).key;
    edit(&mut doc, MixerEdit::RemoveEntry { target: key });
    assert_eq!(
        doc.live_mixer_candidate(&startup).unwrap(),
        LiveMixerCandidate::default()
    );
}

#[test]
fn qualified_initial_chain_is_emitted_in_authored_order_with_only_enabled_owners() {
    let mut doc = load(PROJECT, "existing-post");
    add(&mut doc, MixerTap::Post, GAIN);
    add(&mut doc, MixerTap::Post, "aout1 = ain2\naout2 = ain1");
    let master = doc
        .mixer_channel_id_at(MixerChannelKind::Master, None)
        .unwrap();
    let snapshot = doc.mixer_snapshot();
    let post = &snapshot
        .channels
        .iter()
        .find(|strip| strip.id == master)
        .unwrap()
        .post;
    let [gain, swap] = post.as_slice() else {
        panic!("expected two inserts")
    };
    let change = edit(
        &mut doc,
        MixerEdit::SetEntryEnabled {
            target: gain.id.clone(),
            enabled: false,
        },
    );
    let plan = doc.to_realtime_engine_plan().unwrap();
    let startup = doc.prepare_live_mixer_startup(&plan).unwrap();
    assert_eq!(
        startup.initial(),
        &doc.live_mixer_candidate(&startup).unwrap()
    );
    let [gain, processor] = startup.initial().processors.as_slice() else {
        panic!("expected both entries")
    };
    assert!(!gain.enabled);
    assert_eq!(processor.key, swap.id);
    assert!(startup.csd_text.contains(";@blue-live-mixer-site 1\n"));
    let stock = plan
        .playback
        .csd_text
        .split_once("instr BlueMixer")
        .unwrap()
        .1;
    let live = startup.csd_text.split_once("instr BlueMixer").unwrap().1;
    // The mixer block only: the unused probe of the stock text stays behind.
    let live = live.split_once("endin").unwrap().0;
    assert!(stock.contains("blueEffect0("));
    assert!(!live.contains("blueEffect0("));
    assert!(startup.csd_text.contains("aMixWet1 = aRight * 1"));
    assert!(startup.csd_text.contains("aMixWet2 = aLeft * 1"));
    assert!(!startup.csd_text.contains("opcode blueMixerWarmStage0,"));
    assert!(!live.contains("blueWarm[0] create"));
    assert!(live.contains("blueWarm[1] create opcoderef(\"blueMixerWarmStage1\")"));
    assert!(live.contains("kBlueWarmOwned[] init 2"));
    assert!(!live.contains("kBlueWarmOwned[0] = 1"));
    assert!(live.contains("if kBlueWarmCycle == 0 then\nkBlueWarmOwned[1] = 1\nendif"));
    let bounds = live
        .find("if kMixEntry >= 0 && kMixEntry < iBlueWarmSize then")
        .unwrap();
    let valid = live
        .find("if kBlueWarmOwned[kMixEntry] == 1 && kBlueWarmSeen[kMixEntry] != kBlueWarmCycle")
        .unwrap();
    let perform = live.find("perf blueWarm[kMixEntry]").unwrap();
    let cold = live
        .find("kMixColdStatus perf blueMixerColdInstr0")
        .unwrap();
    assert!(bounds < valid && valid < perform && perform < cold);
    assert!(live.contains("if kMixColdOk == 1 then\nkMixComplete blueMixerEnd"));
    doc.replay(&change.inverse).unwrap();
    assert!(doc.live_mixer_candidate(&startup).unwrap().processors[0].enabled);
    assert!(doc.prepare_live_mixer_startup(&plan).is_err());

    for _ in 0..3 {
        add(&mut doc, MixerTap::Post, GAIN);
    }
    let five = doc.live_mixer_candidate(&startup).unwrap();
    assert_eq!(five.processors.len(), 5);
    let plan = doc.to_realtime_engine_plan().unwrap();
    let expanded = doc.prepare_live_mixer_startup(&plan).unwrap();
    assert_eq!(expanded.initial(), &five);
    assert!(
        expanded
            .csd_text
            .contains(";@blue-live-mixer-site 0 1 2 3 4\n")
    );
    assert!(plan.playback.csd_text.contains("blueEffect4("));
}

/// The study's existing Post knob without unrelated Pre processing or UDOs.
fn manual_gain_study() -> String {
    let mut xml = include_str!("../../../fixtures/mixer-insert-study.blue")
        .replace("<mixer>", r#"<mixer panningEnabled="false">"#);
    let pre = xml.find(r#"<effectsChain bin="pre">"#).unwrap();
    let post = xml[pre..].find(r#"<effectsChain bin="post">"#).unwrap() + pre;
    xml.replace_range(pre..post, r#"<effectsChain bin="pre"/>"#);
    let start = xml.find("<opcodeList>").unwrap();
    let end = xml.find("</opcodeList>").unwrap() + "</opcodeList>".len();
    xml.replace_range(start..end, "");
    xml
}

#[test]
fn manual_master_gain_reads_the_same_writer_through_edits_and_replay() {
    let mut doc = load(&manual_gain_study(), "writer");
    let plan = doc.to_realtime_engine_plan().unwrap();
    let stock = plan.playback.csd_text.clone();
    let disk = doc.to_disk_csd().unwrap();
    let xml = doc.project().unwrap().save_xml();
    let fixed = doc.prepare_live_mixer_startup(&plan).unwrap();
    let routed = doc.prepare_live_mixer_routing(&plan).unwrap();
    let initial = gain(fixed.initial().clone());
    assert!(initial.binding.is_some());
    assert!(initial.cold_definition().is_none());
    assert_eq!(routed.initial(), fixed.initial());
    let writer = plan
        .controls
        .iter()
        .find(|c| c.parameter_id == "master-post-gain")
        .unwrap();
    assert_eq!(writer.owner, initial.key);
    for csd in [&fixed.csd_text, &routed.csd_text] {
        let (globals, wrappers) = csd.split_once("opcode blueMixerWarmStage0,").unwrap();
        assert!(globals.contains(&writer.channel));
        assert!(
            wrappers.find("endop").unwrap() < wrappers.find("iMixAttached blueMixerBind").unwrap()
        );
        for (out, bus) in [(1, "aLeft"), (2, "aRight")] {
            assert!(csd.contains(&format!("aMixWet{out} = {bus} * {}\n", writer.channel)));
        }
    }
    assert_eq!(plan.playback.csd_text, stock);
    assert_eq!(doc.to_disk_csd().unwrap(), disk);
    assert_eq!(doc.project().unwrap().save_xml(), xml);
    let before = routed.live_state(&plan, &doc).unwrap();
    let change = edit(
        &mut doc,
        MixerEdit::EditEffect {
            target: initial.key.clone(),
            edits: vec![EffectEdit::Widget {
                edit: blue_data::project::BsbEdit::SetValue {
                    widget: "post-knob".into(),
                    value: 0.5,
                },
            }],
        },
    );
    let after = routed.live_state(&plan, &doc).unwrap();
    let update = before.update_to(&after).unwrap();
    assert_eq!(update.values.len(), 1);
    assert_eq!(update.values[0].channel, writer.channel);
    assert_eq!(update.values[0].value, 0.5);
    assert_eq!(doc.live_mixer_candidate(&fixed).unwrap(), *fixed.initial());
    assert_eq!(
        doc.live_mixer_routing_update(&routed).unwrap().effect(),
        fixed.initial()
    );
    assert!(doc.prepare_live_mixer_startup(&plan).is_err());
    let changed = doc.project().unwrap().save_xml();
    let reopened = load(&changed, "reopened");
    let new_plan = reopened.to_realtime_engine_plan().unwrap();
    assert!(reopened.prepare_live_mixer_startup(&new_plan).is_ok());
    assert!(reopened.live_mixer_candidate(&fixed).is_err());
    let redo = doc.replay(&change.inverse).unwrap();
    assert_eq!(doc.project().unwrap().save_xml(), xml);
    doc.replay(&redo.inverse).unwrap();
    assert_eq!(doc.project().unwrap().save_xml(), changed);
    assert_eq!(doc.live_mixer_candidate(&fixed).unwrap(), *fixed.initial());
}

// Saved owners can share local widget IDs even though Duplicate and Paste rekey them.
fn saved_same_name_gains() -> String {
    let mut xml = manual_gain_study();
    let start = xml.find("<effect>").unwrap();
    let end = xml.find("</effect>").unwrap() + "</effect>".len();
    let copy = xml[start..end].replace("master-post-gain", "other-gain");
    xml.insert_str(end, &copy);
    xml
}

#[test]
fn reloaded_gains_with_the_same_widget_id_write_only_the_edited_owners_channel() {
    let saved = load(&saved_same_name_gains(), "original")
        .project()
        .unwrap()
        .save_xml();
    let mut doc = load(&saved, "reopened");
    assert_eq!(doc.project().unwrap().save_xml(), saved);
    let plan = doc.to_realtime_engine_plan().unwrap();
    let routed = doc.prepare_live_mixer_routing(&plan).unwrap();
    let [first, second] = routed.initial().processors.as_slice() else {
        panic!("expected two saved gains")
    };
    assert_ne!(first.key, second.key);
    let a = doc.effect_snapshot(&first.key).unwrap();
    let b = doc.effect_snapshot(&second.key).unwrap();
    assert_eq!(a.name, b.name);
    assert_eq!(a.interface.widgets[1].id, "post-knob");
    assert_eq!(b.interface.widgets[1].id, "post-knob");

    let state = |doc: &ProjectDocument| routed.live_state(&plan, doc).unwrap();
    let mut previous = state(&doc);
    let left = previous
        .manual_preview(&first.key, "master-post-gain", 0.5)
        .unwrap();
    let right = previous
        .manual_preview(&second.key, "other-gain", 0.5)
        .unwrap();
    assert_ne!(left.channel, right.channel);
    // A matching preview and delta could still agree on a swapped channel.
    // Inspect the two actual Csound reads for each compiled slot.
    for (slot, owner, parameter, preview) in [
        (0, first, "master-post-gain", &left),
        (1, second, "other-gain", &right),
    ] {
        let writer = plan
            .controls
            .iter()
            .find(|control| control.owner == owner.key && control.parameter_id == parameter)
            .unwrap();
        assert_eq!(preview.channel, writer.channel);
        let (_, tail) = routed
            .csd_text
            .split_once(&format!("opcode blueMixerWarmStage{slot},"))
            .unwrap();
        let (stage, _) = tail.split_once("endop").unwrap();
        for (out, bus) in [(1, "aLeft"), (2, "aRight")] {
            assert!(stage.contains(&format!("aMixWet{out} = {bus} * {}\n", writer.channel)));
        }
    }
    assert!(
        previous
            .manual_preview(&first.key, &right.parameter_id, 0.5)
            .is_err()
    );
    assert!(
        previous
            .manual_preview(&second.key, &left.parameter_id, 0.5)
            .is_err()
    );

    let mut check_write =
        |doc: &ProjectDocument, preview: &blue_data::project::EngineManualValue, value: f64| {
            let current = state(doc);
            let update = previous.update_to(&current).unwrap();
            assert!(update.deferred.is_none());
            let [write] = update.values.as_slice() else {
                panic!("expected only the edited gain to change")
            };
            assert_eq!(write.owner, preview.owner);
            assert_eq!(write.parameter_id, preview.parameter_id);
            assert_eq!(write.channel, preview.channel);
            assert_eq!(write.value, value);
            previous = current;
        };
    let mut changes = Vec::new();
    for (owner, preview, value) in [(first, left, 0.25), (second, right, 0.5)] {
        assert_eq!(preview.owner, owner.key);
        assert_eq!(
            owner.binding.as_ref().unwrap().parameter_id(),
            preview.parameter_id
        );
        let change = edit(
            &mut doc,
            MixerEdit::EditEffect {
                target: owner.key.clone(),
                edits: vec![EffectEdit::Widget {
                    edit: blue_data::project::BsbEdit::SetValue {
                        widget: "post-knob".into(),
                        value,
                    },
                }],
            },
        );
        check_write(&doc, &preview, value);
        changes.push((change, preview));
    }
    for (change, preview) in changes.into_iter().rev() {
        doc.replay(&change.inverse).unwrap();
        check_write(&doc, &preview, 0.75);
    }
    assert_eq!(doc.project().unwrap().save_xml(), saved);
}

#[test]
fn warm_same_name_gains_follow_order_and_bypass_but_cannot_retire() {
    let xml = saved_same_name_gains();
    let mut doc = load(&xml, "order");
    let plan = doc.to_realtime_engine_plan().unwrap();
    let fixed = doc.prepare_live_mixer_startup(&plan).unwrap();
    let routed = doc.prepare_live_mixer_routing(&plan).unwrap();
    let first = &fixed.initial().processors[0];
    let second = &fixed.initial().processors[1];
    assert_ne!(first.binding, second.binding);
    assert_ne!(first.key, second.key);
    edit(
        &mut doc,
        MixerEdit::MoveEntry {
            target: first.key.clone(),
            tap: MixerTap::Post,
            index: 2,
        },
    );
    edit(
        &mut doc,
        MixerEdit::SetEntryEnabled {
            target: first.key.clone(),
            enabled: false,
        },
    );
    let reordered = doc.live_mixer_candidate(&fixed).unwrap();
    assert_eq!(reordered.processors[0], *second);
    assert_eq!(reordered.processors[1].binding, first.binding);
    assert!(!reordered.processors[1].enabled);
    assert_eq!(
        doc.live_mixer_routing_effect_candidate(&routed).unwrap(),
        reordered
    );
    // Project this bypass and move, but do not deliver it to a performer.
    let queued = doc.live_mixer_routing_update(&routed).unwrap();
    assert!(!queued.retain_effect());
    let removed = edit(
        &mut doc,
        MixerEdit::RemoveEntry {
            target: first.key.clone(),
        },
    );
    assert!(doc.live_mixer_candidate(&fixed).is_err());
    assert!(routed.live_state(&plan, &doc).is_err());
    assert_eq!(
        doc.live_mixer_routing_effect_candidate(&routed).unwrap(),
        reordered
    );
    let fallback = doc.live_mixer_routing_update(&routed).unwrap();
    assert!(fallback.retain_effect());
    assert_eq!(fallback.effect(), queued.effect());
    doc.replay(&removed.inverse).unwrap();
    assert!(
        !doc.live_mixer_routing_update(&routed)
            .unwrap()
            .retain_effect()
    );
    assert_eq!(doc.live_mixer_candidate(&fixed).unwrap(), reordered);
    assert!(routed.live_state(&plan, &doc).is_ok());
}

#[test]
fn manual_gain_rejects_wrong_writers_automation_and_other_processing() {
    let xml = manual_gain_study();
    let doc = load(&xml, "reject");
    let plan = doc.to_realtime_engine_plan().unwrap();
    let index = plan
        .controls
        .iter()
        .position(|c| c.parameter_id == "master-post-gain")
        .unwrap();
    for case in 0..5 {
        let mut wrong = plan.clone();
        match case {
            0 => wrong.controls[index].owner.push('x'),
            1 => wrong.controls[index].manual_locked = true,
            2 => wrong.controls[index].channel.push('x'),
            3 => wrong.controls.push(plan.controls[index].clone()),
            _ => {
                wrong.controls.remove(index);
            }
        }
        assert!(doc.prepare_live_mixer_startup(&wrong).is_err());
        assert!(doc.prepare_live_mixer_routing(&wrong).is_err());
    }
    for input in [

        xml.replace("<maximum>1</maximum>", "<maximum>2</maximum>"),
        xml.replace("ain2 *", "ain1 *"),
        xml.replace("ain2 * &lt;gain&gt;", "ain2 * 0.25"),
        xml.replace("</code>", "\naout2 = ain2</code>"),
        xml.replace("<enabled>true</enabled>\n          <numIns>", "<enabled>false</enabled>\n          <numIns>"),
        xml.replace(r#"bdresolution="-1"/>"#, r#"bdresolution="-1" automationEnabled="true"><line version="2" min="0" max="1" bdresolution="-1"><points>0,0.25 0.5,0.75</points></line></parameter>"#)
          .replace(r#"<soundLayer name="Layer 1">"#, r#"<soundLayer name="Layer 1" automationSelectedIndex="0"><parameterId>master-post-gain</parameterId>"#),
    ] {
        let doc = load(&input, "invalid");
        let stock = doc.to_realtime_engine_plan().unwrap();
        assert!(doc.prepare_live_mixer_startup(&stock).is_err(), "{input}");
        assert!(doc.prepare_live_mixer_routing(&stock).is_err());
    }
}

#[test]
fn disabled_knob_automation_has_no_live_writer() {
    let xml = manual_gain_study().replace("<automationAllowed>true", "<automationAllowed>false");
    let doc = load(&xml, "blocked");
    assert!(doc.live_master_rack().is_err());
    assert!(doc.to_realtime_engine_plan().is_err());
}

#[test]
fn a_replacement_knob_cannot_inherit_its_predecessors_writer() {
    use blue_data::project::{BsbEdit, BsbWidgetType};
    const ID: &str = "bsb-design-replacement-parameter-0";
    let xml = manual_gain_study()
        .replace("master-post-gain", ID)
        .replace("post-knob", "replacement");
    let mut doc = load(&xml, "replacement");
    let plan = doc.to_realtime_engine_plan().unwrap();
    let fixed = doc.prepare_live_mixer_startup(&plan).unwrap();
    let owner = &fixed.initial().processors[0].key;
    let before = plan.running_state(&doc).unwrap();
    let routed_plan = doc.to_realtime_engine_plan().unwrap();
    let routed = doc.prepare_live_mixer_routing(&routed_plan).unwrap();
    let routed_before = routed.installed_controls(&routed_plan, &doc).unwrap();
    let old = before.manual_preview(owner, ID, 0.3).unwrap();
    let definition = |code: &str| EffectEdit::Definition {
        name: "Gain".into(),
        inputs: 2,
        outputs: 2,
        modern: false,
        code: code.into(),
        comments: String::new(),
    };
    let widget = |edit| EffectEdit::Widget { edit };
    let update = |edits| MixerEdit::EditEffect {
        target: owner.clone(),
        edits,
    };
    let remove = edit(
        &mut doc,
        update(vec![
            definition("aout1 = ain1 * 0.25\naout2 = ain2 * 0.25"),
            widget(BsbEdit::RemoveWidgets {
                widgets: vec!["replacement".into()],
            }),
        ]),
    );
    let add = edit(
        &mut doc,
        update(vec![
            widget(BsbEdit::AddWidget {
                parent: None,
                widget: "replacement".into(),
                kind: BsbWidgetType::Knob,
                x: 12,
                y: 36,
            }),
            widget(BsbEdit::RenameWidget {
                widget: "replacement".into(),
                name: "gain".into(),
            }),
            definition("aout1 = ain1 * <gain>\naout2 = ain2 * <gain>"),
        ]),
    );
    let fresh = doc.to_realtime_engine_plan().unwrap();
    assert!(fresh.manual_preview(&doc, owner, ID, 0.4).is_ok());
    assert!(doc.live_mixer_candidate(&fixed).is_err());
    assert!(plan.manual_preview(&doc, owner, ID, 0.4).is_err());
    let replaced = plan.running_state(&doc).unwrap();
    assert!(replaced.manual_preview(owner, ID, 0.4).is_err());
    let set = edit(
        &mut doc,
        update(vec![widget(BsbEdit::SetValue {
            widget: "replacement".into(),
            value: 0.5,
        })]),
    );
    let changed = plan.running_state(&doc).unwrap();
    let installed = routed.installed_controls(&routed_plan, &doc).unwrap();
    assert!(
        !routed_before
            .update_to(&installed)
            .unwrap()
            .values
            .iter()
            .any(|v| v.channel == old.channel)
    );
    for state in [&changed, &installed] {
        assert!(state.manual_preview(owner, ID, 0.4).is_err());
        let fader = &plan.controls[0];
        assert_ne!(fader.channel, old.channel);
        assert!(
            state
                .manual_preview(&fader.owner, &fader.parameter_id, -6.0)
                .is_ok()
        );
    }
    for state in [&before, &replaced] {
        assert!(
            !state
                .update_to(&changed)
                .unwrap()
                .values
                .iter()
                .any(|value| value.channel == old.channel)
        );
    }
    let redo: Vec<_> = [set, add, remove]
        .into_iter()
        .map(|edit| doc.replay(&edit.inverse).unwrap())
        .collect();
    assert_eq!(doc.live_mixer_candidate(&fixed).unwrap(), *fixed.initial());
    assert_eq!(
        plan.running_state(&doc)
            .unwrap()
            .manual_preview(owner, ID, 0.4)
            .unwrap()
            .channel,
        old.channel
    );
    for change in redo.into_iter().rev() {
        doc.replay(&change.inverse).unwrap();
    }
    assert!(doc.live_mixer_candidate(&fixed).is_err());
    assert!(plan.manual_preview(&doc, owner, ID, 0.4).is_err());
    assert!(fresh.manual_preview(&doc, owner, ID, 0.4).is_ok());
}

fn manual_pre_study() -> String {
    let mut xml = include_str!("../../../fixtures/mixer-insert-study.blue").to_owned();
    while let Some(start) = xml.find("<opcodeList>") {
        let end = xml.find("</opcodeList>").unwrap() + "</opcodeList>".len();
        xml.replace_range(start..end, "");
    }
    xml
}

#[test]
fn master_pre_stays_in_the_stock_gate_bank_ahead_of_the_live_post_rack() {
    let mut doc = load(&manual_pre_study(), "both-taps");
    let disk = doc.to_disk_csd().unwrap();
    let plan = doc.to_realtime_engine_plan().unwrap();
    let fixed = doc.prepare_live_mixer_startup(&plan).unwrap();
    assert!(doc.prepare_live_mixer_routing(&plan).is_err());
    let master = doc.mixer_snapshot().channels.pop().unwrap();
    let pre = &master.pre[0].id;
    let post = &master.post[0].id;
    let writer = plan
        .controls
        .iter()
        .find(|c| c.parameter_id == "master-pre-gain")
        .unwrap();
    assert_eq!(&writer.owner, pre);
    assert_eq!(&gain(fixed.initial().clone()).key, post);
    let body = fixed
        .csd_text
        .split_once("instr BlueMixer")
        .unwrap()
        .1
        .split_once("endin")
        .unwrap()
        .0;
    let stock = plan
        .playback
        .csd_text
        .split_once("instr BlueMixer")
        .unwrap()
        .1;
    let pre_start = stock.find("if kMixGateState_").unwrap();
    let fader_end = stock.find("ga_bluesub_Master_1 *= ktempdb").unwrap()
        + "ga_bluesub_Master_1 *= ktempdb".len();
    let span = &stock[pre_start..fader_end];
    assert_eq!(body.matches("blueEffect0").count(), 1);
    assert!(span.contains("blueEffect0"));
    assert!(body.find(span).unwrap() < body.find("kMixCount blueMixerCount").unwrap());
    assert!(
        fixed
            .csd_text
            .contains(&format!("aout1 = ain1 * {}", writer.channel))
    );
    assert_eq!(doc.to_disk_csd().unwrap(), disk);

    let before = plan.running_state(&doc).unwrap();
    let bypass = edit(
        &mut doc,
        MixerEdit::SetEntryEnabled {
            target: pre.clone(),
            enabled: false,
        },
    );
    let change = before
        .update_to(&plan.running_state(&doc).unwrap())
        .unwrap();
    let gates = change.gates.unwrap();
    let bank = plan.playback.mixer_gate_bindings.as_ref().unwrap();
    for gate in &bank.gates {
        let is_pre = gate.locator.chain_kind == Some("pre");
        assert_eq!(gates[gate.ordinal], if is_pre { 0 } else { gate.initial });
    }
    assert_eq!(doc.live_mixer_candidate(&fixed).unwrap(), *fixed.initial());
    doc.replay(&bypass.inverse).unwrap();
    assert!(doc.prepare_live_mixer_startup(&plan).is_err());

    // Even a rewritten literal cannot process the compiled Pre entry twice.
    let moved = edit(
        &mut doc,
        MixerEdit::MoveEntry {
            target: pre.clone(),
            tap: MixerTap::Post,
            index: 0,
        },
    );
    let rewrite = edit(
        &mut doc,
        MixerEdit::EditEffect {
            target: pre.clone(),
            edits: vec![
                EffectEdit::Definition {
                    name: "Gain".into(),
                    inputs: 2,
                    outputs: 2,
                    modern: false,
                    code: GAIN.into(),
                    comments: String::new(),
                },
                EffectEdit::Widget {
                    edit: blue_data::project::BsbEdit::RemoveWidgets {
                        widgets: vec!["pre-knob".into()],
                    },
                },
            ],
        },
    );
    assert!(doc.live_master_rack().is_ok());
    assert!(doc.live_mixer_candidate(&fixed).is_err());
    doc.replay(&rewrite.inverse).unwrap();
    doc.replay(&moved.inverse).unwrap();
    assert_eq!(doc.live_mixer_candidate(&fixed).unwrap(), *fixed.initial());
}

#[test]
fn master_pre_requires_a_verified_writer_and_gate_and_fixed_stereo_shape() {
    let xml = manual_pre_study();
    let doc = load(&xml, "pre");
    let plan = doc.to_realtime_engine_plan().unwrap();
    let mut wrong = plan.clone();
    wrong
        .controls
        .iter_mut()
        .find(|c| c.parameter_id == "master-pre-gain")
        .unwrap()
        .owner
        .push('x');
    assert!(doc.prepare_live_mixer_startup(&wrong).is_err());
    let mut missing = plan;
    missing.playback.mixer_gate_bindings = None;
    assert!(doc.prepare_live_mixer_startup(&missing).is_err());

    for input in [
        xml.replace("<mixer>", r#"<mixer panningEnabled="true">"#),
        xml.replacen("ain1 *", "tanh(ain1) *", 1),
        xml.replacen("<enabled>true</enabled>\n          <numIns>", "<enabled>false</enabled>\n          <numIns>", 1),
        xml.replacen(r#"bdresolution="-1"/>"#, r#"bdresolution="-1" automationEnabled="true"><line version="2" min="0" max="1" bdresolution="-1"><points>0,0.25 0.5,0.75</points></line></parameter>"#, 1)
            .replace(r#"<soundLayer name="Layer 1">"#, r#"<soundLayer name="Layer 1" automationSelectedIndex="0"><parameterId>master-pre-gain</parameterId>"#),
    ] {
        assert_ne!(input, xml);
        let doc = load(&input, "unsupported");
        let ordinary = doc.to_realtime_engine_plan().unwrap();
        assert!(doc.prepare_live_mixer_startup(&ordinary).is_err());
        assert!(doc.prepare_live_mixer_routing(&ordinary).is_err());
    }
}

fn sparse_ordinary_mixer() -> ProjectDocument {
    let xml = include_str!("../../../fixtures/live-terminal-return.blue")
        .replace("arrangementId=\"1\"", "arrangementId=\"2\"")
        .replace("<name>1</name>", "<name>2</name>")
        .replace("i1 0 6", "i2 0 6")
        .replace(
            "<mixer>",
            "<globalOrcSco><globalOrc>giExample init 1</globalOrc></globalOrcSco><mixer>",
        );
    load(&xml, "ordinary")
}

#[test]
fn ordinary_companions_reject_moving_the_mixer_before_its_source() {
    let doc = sparse_ordinary_mixer();
    let plan = doc.to_realtime_engine_plan().unwrap();
    let mut fixed = doc.prepare_live_mixer_startup(&plan).unwrap();
    let mut routed = doc.prepare_live_mixer_routing(&plan).unwrap();
    assert!(fixed.cold_delay_layout().is_none());
    assert!(routed.cold_delay_layout().is_none());
    assert!(fixed.matches_plan(&plan));
    assert!(routed.matches_plan(&plan));
    for text in [&mut fixed.csd_text, &mut routed.csd_text] {
        let header = "\tinstr 3\t;Blue Mixer Instrument";
        assert!(text.contains(header));
        *text = text.replacen(header, "\tinstr 1\t;Blue Mixer Instrument", 1);
    }
    assert!(!fixed.matches_plan(&plan));
    assert!(!routed.matches_plan(&plan));
}

#[test]
fn only_exact_reduced_companions_match_the_retry_and_later_passes() {
    let mut doc = sparse_ordinary_mixer();
    add(&mut doc, MixerTap::Post, GAIN);
    let target = doc.mixer_snapshot().channels[2].post[0].id.clone();
    edit(
        &mut doc,
        MixerEdit::SetEntryEnabled {
            target,
            enabled: false,
        },
    );
    let plan = doc.to_realtime_engine_plan().unwrap();
    let mut fixed = doc.prepare_live_mixer_startup(&plan).unwrap();
    let mut routed = doc.prepare_live_mixer_routing(&plan).unwrap();
    let mut reduced = plan.without_closed_effects().unwrap();
    assert!(!fixed.matches_plan(&reduced));
    assert!(!routed.matches_plan(&reduced));
    reduced.stub_closed_effects(&mut fixed.csd_text);
    reduced.stub_closed_effects(&mut routed.csd_text);
    for pass in [&plan, &reduced] {
        assert!(fixed.matches_plan(pass));
        assert!(routed.matches_plan(pass));
    }
    reduced.playback.csd_text.push(' ');
    assert!(!fixed.matches_plan(&reduced));
    assert!(!routed.matches_plan(&reduced));
    fixed.csd_text.push(' ');
    routed.csd_text.push(' ');
    assert!(!fixed.matches_plan(&plan));
    assert!(!routed.matches_plan(&plan));
}

#[test]
fn indexed_storage_rejects_a_colliding_user_opcode_before_live_binding() {
    let xml = PROJECT.replace("<mixer>", "<globalOrcSco><globalOrc>opcode blueMixerWarmStage0, aa, aa\naL, aR xin\nxout aL, aR\nendop</globalOrc></globalOrcSco><mixer>");
    let mut doc = load(&xml, "reserved");
    add(&mut doc, MixerTap::Post, GAIN);
    let plan = doc.to_realtime_engine_plan().unwrap();
    assert!(
        plan.playback
            .csd_text
            .contains("opcode blueMixerWarmStage0,")
    );
    assert!(doc.prepare_live_mixer_startup(&plan).is_err());
    assert!(doc.prepare_dynamic_mixer_routing(&plan).is_err());
    assert!(!doc.to_disk_csd().unwrap().contains("blueWarm:Opcode[]"));
}

#[test]
fn startup_names_do_not_reserve_unrelated_text_or_an_unused_wrapper() {
    let xml = PROJECT.replace(
        "<mixer>",
        r#"<globalOrcSco><globalOrc>gkBlueWarmth init 0
SFile = "sounds/blueMixerWarmStage0.wav"
; blueMixerWarmStage0
opcode blueMixerWarmStage01, aa, aa
aL, aR xin
xout aL, aR
endop</globalOrc></globalOrcSco><mixer>"#,
    );
    let mut doc = load(&xml, "unrelated");
    for occupied in [false, true] {
        if occupied {
            add(&mut doc, MixerTap::Post, GAIN);
        }
        let plan = doc.to_realtime_engine_plan().unwrap();
        assert!(plan.playback.csd_text.contains("gkBlueWarmth"));
        doc.prepare_live_mixer_startup(&plan).unwrap();
        // Dynamic routes separately exclude all authored global orchestra code.
    }

    let exact = xml.replace("blueMixerWarmStage01,", "blueMixerWarmStage0,");
    let empty = load(&exact, "unused");
    empty
        .prepare_live_mixer_startup(&empty.to_realtime_engine_plan().unwrap())
        .unwrap();
}
