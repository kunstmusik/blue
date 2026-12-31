use super::*;
use crate::project::EffectEdit;

const DELAYS: &str = include_str!("../../../../../../../../../fixtures/live-delay.blue");

fn one_delay() -> ProjectDocument {
    let mut xml = DELAYS.to_owned();
    let after = xml.find("</effect>").unwrap() + "</effect>".len();
    xml.replace_range(after..xml.find("</effectsChain>").unwrap(), "");
    load(&xml)
}

fn place(
    doc: &mut ProjectDocument,
    key: &str,
    channel: &str,
    tap: MixerTap,
    index: usize,
) -> ProjectChange {
    edit(
        doc,
        MixerEdit::MoveEntryTo {
            target: key.into(),
            channel: channel.into(),
            tap,
            index,
        },
    )
}

#[test]
fn one_initialization_and_one_guarded_dispatch_per_tap() {
    let doc = one_delay();
    let pass = startup(&doc);
    let csd = &pass.csd_text;
    assert_eq!(csd.matches("blueWarm[0] create opcoderef(").count(), 1);
    assert_eq!(csd.matches("init blueWarm[0],").count(), 1);
    for (bus, count) in [
        ("ga_bluemix_0", 2),
        ("ga_bluesub_Master", 1),
        ("aBlueReturn", 2),
    ] {
        assert_eq!(
            csd.matches(&format!("perf blueWarm[kBlueToken], {bus}_0, {bus}_1"))
                .count(),
            count
        );
    }
    assert_eq!(
        csd.matches("perf blueWarm[kMixEntry], ga_bluesub_Master_0, ga_bluesub_Master_1")
            .count(),
        1
    );
    assert_eq!(
        csd.matches("kBlueWarmSeen[kBlueToken] != kBlueWarmCycle")
            .count(),
        5
    );
    assert_eq!(csd.matches("kBlueWarmCycle += 1").count(), 1);
    assert_eq!(
        csd.matches("kBlueWarmSeen[kMixEntry] != kBlueWarmCycle")
            .count(),
        1
    );
    assert_eq!(csd.matches("kMixColdOk = 1").count(), 1);
    assert!(csd.contains("kMixCount blueMixerCount 3"));
    assert!(csd.contains("kMixColdStatus perf blueMixerColdInstr0"));
    assert!(csd.contains("aMixGain blueMixerGain kBlueMode"));
    assert!(!doc.to_disk_csd().unwrap().contains("blueWarm"));
    assert!(
        !doc.to_realtime_engine_plan()
            .unwrap()
            .playback
            .csd_text
            .contains("blueWarm")
    );
    let full = startup(&load(DELAYS));
    assert!(full.dynamic_owners().unwrap().warm_placement().is_none());
    assert!(!full.csd_text.contains("perf blueWarm[kBlueToken]"));
    assert!(
        startup(&load(STUDY))
            .dynamic_owners()
            .unwrap()
            .warm_placement()
            .is_none()
    );
}

#[test]
fn sparse_return_and_disabled_send_preserve_one_warm_owner_across_history() {
    let mut doc = one_delay();
    let pass = startup(&doc);
    let initial = pass.dynamic_owners().unwrap();
    let key = &pass.initial().processors[0].key;
    let [source, master] = doc.mixer_snapshot().channels.try_into().unwrap();
    assert_eq!(initial.warm_placement(), Some((3, 0)));
    edit(&mut doc, MixerEdit::AddSubchannel {});
    let room = bus(&doc, 0);
    edit(
        &mut doc,
        MixerEdit::AddSend {
            channel: source.id.clone(),
            tap: MixerTap::Pre,
            destination: room.clone(),
        },
    );
    let send = doc.mixer_snapshot().channels[0].pre[0].clone();
    if send.enabled {
        edit(
            &mut doc,
            MixerEdit::SetEntryEnabled {
                target: send.id.clone(),
                enabled: false,
            },
        );
    }
    let (graph, base) = resolve(&doc, &pass, &initial);
    assert!(!graph.sends[0].enabled);
    assert_eq!(base.warm_placement(), Some((3, 0)));
    place(&mut doc, key, &source.id, MixerTap::Pre, 0);
    let mut candidate = doc.live_mixer_routing_update(&pass).unwrap();
    assert!(!candidate.retain_unavailable_effects(pass.initial().processors.iter()));
    assert!(!candidate.retain_effect());
    assert_eq!(candidate.effect(), pass.initial());
    let before = candidate.resolve_dynamic(&base, 256, 1024).unwrap();
    assert_eq!(candidate.graph(), &graph);
    assert!(!before.same_switches(&base));
    assert_eq!(before.warm_placement(), Some((0, 0)));
    let change = place(&mut doc, key, &source.id, MixerTap::Pre, 2);
    // A rejected move must never be smuggled in by a later mute.
    assert!(
        doc.live_mixer_routing_gates(&pass)
            .unwrap()
            .resolve_dynamic(&before, 256, 1024)
            .is_err()
    );
    let (across, after) = resolve(&doc, &pass, &before);
    assert_eq!(across, graph);
    assert_eq!(after.warm_placement(), Some((0, 1)));
    assert!(!after.same_switches(&before));
    assert_eq!(target(&after, &send.id), target(&before, &send.id));
    let gates = doc
        .live_mixer_routing_gates(&pass)
        .unwrap()
        .resolve_dynamic(&after, 256, 1024)
        .unwrap();
    assert_eq!(gates.warm_placement(), after.warm_placement());
    let redo = doc.replay(&change.inverse).unwrap();
    let (_, undone) = resolve(&doc, &pass, &gates);
    assert!(undone.same_switches(&before));
    doc.replay(&redo.inverse).unwrap();
    let (_, mut active) = resolve(&doc, &pass, &undone);
    assert!(active.same_switches(&after));
    for (strip, tap, site) in [
        (&room, MixerTap::Post, 5),
        (&room, MixerTap::Pre, 4),
        (&source.id, MixerTap::Post, 1),
        (&master.id, MixerTap::Pre, 2),
        (&master.id, MixerTap::Post, 3),
    ] {
        place(&mut doc, key, strip, tap, 0);
        let (next, owners) = resolve(&doc, &pass, &active);
        assert_eq!(next, graph);
        assert_eq!(owners.warm_placement(), Some((site, 0)));
        active = owners;
    }
}

#[test]
fn removal_cannot_silently_evict_a_return_resident_or_publish_a_refused_move() {
    let mut doc = one_delay();
    let pass = startup(&doc);
    let initial = pass.dynamic_owners().unwrap();
    let key = &pass.initial().processors[0].key;
    let master = doc.mixer_snapshot().channels[1].id.clone();
    edit(&mut doc, MixerEdit::AddSubchannel {});
    let room = bus(&doc, 0);
    place(&mut doc, key, &room, MixerTap::Post, 0);
    let (_, resident) = resolve(&doc, &pass, &initial);
    place(&mut doc, key, &master, MixerTap::Post, 0);
    let (_, returned) = resolve(&doc, &pass, &resident);
    edit(&mut doc, MixerEdit::RemoveSubchannel { target: room });
    let mut candidate = doc.live_mixer_routing_update(&pass).unwrap();
    assert!(candidate.resolve_dynamic(&resident, 256, 1024).is_err());
    assert_eq!(
        candidate
            .resolve_dynamic(&returned, 256, 1024)
            .unwrap()
            .warm_placement(),
        Some((3, 0))
    );
}

#[test]
fn warm_projection_rejects_changed_definition_competing_owner_and_identical_replacement() {
    let mut doc = one_delay();
    let pass = startup(&doc);
    let key = &pass.initial().processors[0].key;
    let source = doc.mixer_snapshot().channels[0].id.clone();
    place(&mut doc, key, &source, MixerTap::Pre, 0);
    let code = DELAYS
        .split_once("<code>")
        .unwrap()
        .1
        .split_once("</code>")
        .unwrap()
        .0;
    for operation in [
        MixerEdit::EditEffect {
            target: key.clone(),
            edits: vec![EffectEdit::Definition {
                name: "Delay".into(),
                inputs: 2,
                outputs: 2,
                modern: true,
                code: code.replace("0.04", "0.08"),
                comments: String::new(),
            }],
        },
        MixerEdit::DuplicateEffect {
            target: key.clone(),
        },
    ] {
        let change = edit(&mut doc, operation);
        assert!(doc.live_mixer_routing_update(&pass).is_err());
        assert!(
            doc.live_mixer_routing_gates(&pass)
                .unwrap()
                .resolve_dynamic(&pass.dynamic_owners().unwrap(), 256, 1024)
                .is_err()
        );
        doc.replay(&change.inverse).unwrap();
        assert!(doc.live_mixer_routing_update(&pass).is_ok());
    }
    edit(
        &mut doc,
        MixerEdit::DuplicateEffect {
            target: key.clone(),
        },
    );
    edit(
        &mut doc,
        MixerEdit::RemoveEntry {
            target: key.clone(),
        },
    );
    assert!(doc.live_mixer_routing_update(&pass).is_err());
}

#[test]
fn ordinary_master_rack_survives_bypass_reordering_insertion_retirement_and_undo() {
    let mut doc = one_delay();
    let pass = startup(&doc);
    let key = &pass.initial().processors[0].key;
    let mut owners = pass.dynamic_owners().unwrap();
    let mut check = |doc: &ProjectDocument| {
        let mut candidate = doc.live_mixer_routing_update(&pass).unwrap();
        assert_eq!(candidate.effect(), &doc.live_master_rack().unwrap());
        assert!(!candidate.retain_effect());
        owners = candidate.resolve_dynamic(&owners, 256, 1024).unwrap();
        assert_eq!(owners.warm_placement(), Some((pass.post_site, 0)));
    };
    for operation in [
        MixerEdit::SetEntryEnabled {
            target: key.clone(),
            enabled: false,
        },
        MixerEdit::SetEntryEnabled {
            target: key.clone(),
            enabled: true,
        },
        MixerEdit::DuplicateEffect {
            target: key.clone(),
        },
        MixerEdit::MoveEntry {
            target: key.clone(),
            tap: MixerTap::Post,
            index: 2,
        },
        MixerEdit::RemoveEntry {
            target: key.clone(),
        },
    ] {
        let change = edit(&mut doc, operation);
        check(&doc);
        let redo = doc.replay(&change.inverse).unwrap();
        check(&doc);
        doc.replay(&redo.inverse).unwrap();
        check(&doc);
    }
}

#[test]
fn assignment_changes_allow_master_mute_and_undo_only_at_the_confirmed_delay_site() {
    for moved in [false, true] {
        let mut doc = one_delay();
        let pass = startup(&doc);
        let key = &pass.initial().processors[0].key;
        let [source, master] = doc.mixer_snapshot().channels.try_into().unwrap();
        let mut owners = pass.dynamic_owners().unwrap();
        if moved {
            place(&mut doc, key, &source.id, MixerTap::Pre, 0);
            owners = resolve(&doc, &pass, &owners).1;
        }
        let patch = doc.arrangement_patch(crate::project::ArrangementEdit::SetEnabled {
            target: doc.instrument_targets()[0].id.clone(),
            enabled: false,
        });
        doc.submit(ProjectOperation::Arrangement(patch))
            .unwrap()
            .unwrap();
        assert!(doc.live_mixer_routing_update(&pass).is_err());
        let mute = edit(
            &mut doc,
            MixerEdit::SetChannelGates {
                target: master.id,
                muted: Some(true),
                solo: None,
            },
        );
        let mut closing = doc.live_mixer_routing_gates(&pass).unwrap();
        let closed = closing.resolve_dynamic(&owners, 256, 1024).unwrap();
        assert_eq!(closing.graph().strips.last().unwrap().gate, 0.);
        doc.replay(&mute.inverse).unwrap();
        let mut opening = doc.live_mixer_routing_gates(&pass).unwrap();
        let opened = opening.resolve_dynamic(&closed, 256, 1024).unwrap();
        assert_eq!(opening.graph().strips.last().unwrap().gate, 1.);
        assert_eq!(opened.warm_placement(), owners.warm_placement());
        assert!(opening.retain_effect());
        assert!(doc.live_mixer_routing_update(&pass).is_err());

        place(&mut doc, key, &source.id, MixerTap::Post, 0);
        assert!(
            doc.live_mixer_routing_gates(&pass)
                .unwrap()
                .resolve_dynamic(&closed, 256, 1024)
                .is_err()
        );
    }
}

#[test]
fn pending_transfer_only_allows_a_strictly_tighter_gate_on_the_installed_path() {
    let mut doc = one_delay();
    let pass = startup(&doc);
    let initial = pass.dynamic_owners().unwrap();
    let source = doc.mixer_snapshot().channels[0].id.clone();
    place(
        &mut doc,
        &pass.initial().processors[0].key,
        &source,
        MixerTap::Pre,
        0,
    );
    let mute = edit(
        &mut doc,
        MixerEdit::SetChannelGates {
            target: source,
            muted: Some(true),
            solo: None,
        },
    );
    let mut gates = doc.live_mixer_routing_gates(&pass).unwrap();
    let tighter = gates.resolve_dynamic(&initial, 256, 1024).unwrap();
    assert_eq!(tighter.warm_placement(), initial.warm_placement());
    assert_eq!(gates.graph().strips[0].gate, 0.);
    doc.replay(&mute.inverse).unwrap();
    assert!(
        doc.live_mixer_routing_gates(&pass)
            .unwrap()
            .resolve_dynamic(&tighter, 256, 1024)
            .is_err()
    );
}

#[test]
fn an_unqualified_warm_rack_can_only_close_gates_on_the_last_confirmed_graph() {
    for moved in [false, true] {
        let mut doc = one_delay();
        let pass = startup(&doc);
        let key = &pass.initial().processors[0].key;
        let [source, master] = doc.mixer_snapshot().channels.try_into().unwrap();
        let mut owners = pass.dynamic_owners().unwrap();
        if moved {
            place(&mut doc, key, &source.id, MixerTap::Pre, 0);
            owners = resolve(&doc, &pass, &owners).1;
        }
        let mut operations = vec![
            MixerEdit::EditEffect {
                target: key.clone(),
                edits: vec![EffectEdit::Definition {
                    name: "Delay".into(),
                    inputs: 2,
                    outputs: 2,
                    modern: true,
                    code: "aout1 = ain1 * 0.5\naout2 = ain2 * 0.25".into(),
                    comments: String::new(),
                }],
            },
            MixerEdit::AddEffect {
                channel: source.id.clone(),
                tap: MixerTap::Post,
                edits: vec![],
            },
        ];
        if moved {
            operations.push(MixerEdit::RemoveEntry {
                target: key.clone(),
            });
        }
        for operation in operations {
            let removal = matches!(operation, MixerEdit::RemoveEntry { .. });
            let invalid = edit(&mut doc, operation);
            let full = doc.live_mixer_routing_update(&pass);
            if removal {
                // A missing owner proposes an empty home rack. Only the
                // host knows that its last receipt was a transferred token,
                // and rejects retiring that owner away from Master Post.
                assert!(full.unwrap().effect().processors.is_empty());
            } else {
                assert!(full.is_err());
            }
            let gates = |doc: &ProjectDocument| doc.live_mixer_routing_gates(&pass).unwrap();
            assert!(gates(&doc).resolve_dynamic(&owners, 256, 1024).is_err());
            let muted = edit(
                &mut doc,
                MixerEdit::SetChannelGates {
                    target: master.id.clone(),
                    muted: Some(true),
                    solo: None,
                },
            );
            let mut closing = gates(&doc);
            let closed = closing.resolve_dynamic(&owners, 256, 1024).unwrap();
            assert_eq!(closed.warm_placement(), owners.warm_placement());
            assert_eq!(closing.graph().strips.last().unwrap().gate, 0.);
            assert!(closing.retain_effect());
            assert!(gates(&doc).resolve_dynamic(&closed, 256, 1024).is_err());
            doc.replay(&muted.inverse).unwrap();
            assert!(gates(&doc).resolve_dynamic(&closed, 256, 1024).is_err());
            doc.replay(&invalid.inverse).unwrap();
            assert!(gates(&doc).resolve_dynamic(&closed, 256, 1024).is_ok());
        }
    }
}

#[test]
fn transferred_bypass_only_changes_the_switch_across_undo_and_redo() {
    let mut doc = one_delay();
    let pass = startup(&doc);
    assert!(pass.csd_text.contains("kBlueMode == 1"));
    assert!(pass.csd_text.contains("elseif kBlueToken != -1 then"));
    let key = &pass.initial().processors[0].key;
    let source = doc.mixer_snapshot().channels[0].id.clone();
    place(&mut doc, key, &source, MixerTap::Pre, 0);
    let (graph, mut owners) = resolve(&doc, &pass, &pass.dynamic_owners().unwrap());
    let mut change = edit(
        &mut doc,
        MixerEdit::SetEntryEnabled {
            target: key.clone(),
            enabled: false,
        },
    );
    for enabled in [false, true, false] {
        let mut proposal = doc.live_mixer_routing_update(&pass).unwrap();
        assert!(!proposal.retain_effect());
        let processor = &proposal.effect().processors[0];
        assert!(processor.matches_owner(&pass.initial().processors[0]));
        assert_eq!(processor.enabled, enabled);
        owners = proposal.resolve_dynamic(&owners, 256, 1024).unwrap();
        assert_eq!(owners.warm_placement(), Some((0, 0)));
        assert_eq!(proposal.graph(), &graph);
        change = doc.replay(&change.inverse).unwrap();
    }
}

fn bound_gain_xml() -> String {
    let mut xml = include_str!("../../../../../../../../../fixtures/mixer-insert-study.blue")
        .replace("<mixer>", r#"<mixer panningEnabled="false">"#);
    let start = xml.find(r#"<channelList list="subChannels">"#).unwrap();
    let end = xml[start..].find("</channelList>").unwrap() + start + "</channelList>".len();
    xml.replace_range(start..end, "");
    let pre = xml.find(r#"<effectsChain bin="pre">"#).unwrap();
    let post = xml[pre..].find(r#"<effectsChain bin="post">"#).unwrap() + pre;
    xml.replace_range(pre..post, r#"<effectsChain bin="pre"/>"#);
    let start = xml.find("<opcodeList>").unwrap();
    let end = xml.find("</opcodeList>").unwrap() + "</opcodeList>".len();
    xml.replace_range(start..end, "");
    xml
}

fn bound_gain() -> ProjectDocument {
    load(&bound_gain_xml())
}

#[test]
fn moved_gain_reads_both_lanes_from_one_compiled_writer_across_sends_and_history() {
    let mut doc = bound_gain();
    let plan = doc.to_realtime_engine_plan().unwrap();
    let pass = doc.prepare_dynamic_mixer_routing(&plan).unwrap();
    let start = pass.dynamic_owners().unwrap();
    let processor = &pass.initial().processors[0];
    let key = &processor.key;
    let writer = plan.controls.iter().find(|c| c.owner == *key).unwrap();
    assert_eq!(writer.parameter_id, "master-post-gain");
    assert!(processor.binding.is_some() && processor.stateful.is_none());
    assert_eq!(
        pass.csd_text.matches("opcode blueMixerWarmStage0,").count(),
        1
    );
    assert_eq!(
        pass.csd_text.matches("perf blueWarm[kBlueToken]").count(),
        5
    );
    for (out, input) in [(1, "aLeft"), (2, "aRight")] {
        let line = format!("aMixWet{out} = {input} * {}\n", writer.channel);
        assert_eq!(pass.csd_text.matches(&line).count(), 1);
    }
    let source = doc.mixer_snapshot().channels[0].id.clone();
    edit(&mut doc, MixerEdit::AddSubchannel {});
    let room = bus(&doc, 0);
    edit(
        &mut doc,
        MixerEdit::AddSend {
            channel: source.clone(),
            tap: MixerTap::Pre,
            destination: room.clone(),
        },
    );
    let (_, home) = resolve(&doc, &pass, &start);
    place(&mut doc, key, &source, MixerTap::Pre, 0);
    let (_, before) = resolve(&doc, &pass, &home);
    let change = place(&mut doc, key, &source, MixerTap::Pre, 2);
    let candidate = doc.live_mixer_routing_update(&pass).unwrap();
    assert!(!before.matches_warm_placement(&candidate));
    assert_eq!(candidate.effect(), pass.initial());
    let (_, after) = resolve(&doc, &pass, &before);
    assert!(after.matches_warm_placement(&candidate));
    assert_eq!(after.warm_placement(), Some((0, 1)));
    let undo = doc.replay(&change.inverse).unwrap();
    let (_, restored) = resolve(&doc, &pass, &after);
    assert!(restored.same_switches(&before));
    doc.replay(&undo.inverse).unwrap();
    let (_, redone) = resolve(&doc, &pass, &restored);
    assert!(redone.same_switches(&after));
    place(&mut doc, key, &room, MixerTap::Post, 0);
    let (_, moved) = resolve(&doc, &pass, &redone);
    assert_eq!(moved.warm_placement(), Some((5, 0)));
    let prior = pass.live_state(&plan, &doc).unwrap();
    edit(
        &mut doc,
        MixerEdit::EditEffect {
            target: key.clone(),
            edits: vec![EffectEdit::Widget {
                edit: crate::project::BsbEdit::SetValue {
                    widget: "post-knob".into(),
                    value: 0.5,
                },
            }],
        },
    );
    let current = pass.installed_controls(&plan, &doc).unwrap();
    let update = prior.update_to(&current).unwrap();
    assert_eq!(update.values.len(), 1);
    assert_eq!(update.values[0].channel, writer.channel);
    assert_eq!(update.values[0].value, 0.5);
    assert_eq!(
        doc.live_mixer_routing_update(&pass).unwrap().effect(),
        pass.initial()
    );
}

#[test]
fn bound_gain_hands_off_its_original_writer_and_rejects_definition_changes_and_copies() {
    for moved in [false, true] {
        let mut doc = bound_gain();
        let plan = doc.to_realtime_engine_plan().unwrap();
        let pass = doc.prepare_dynamic_mixer_routing(&plan).unwrap();
        let key = &pass.initial().processors[0].key;
        let id = "master-post-gain";
        if moved {
            let source = doc.mixer_snapshot().channels[0].id.clone();
            place(&mut doc, key, &source, MixerTap::Post, 0);
        }
        let before = pass.live_state(&plan, &doc).unwrap();
        assert!(before.preview_values(key, id, 0.5).is_ok());
        let snapshot = doc.automation_snapshot();
        let patch = doc.automation_patch(
            snapshot.layers[0].id.clone(),
            crate::project::AutomationEdit::Assign {
                owner: key.clone(),
                id: id.into(),
                enable: true,
            },
        );
        let change = doc
            .submit(ProjectOperation::Automation(patch))
            .unwrap()
            .unwrap();
        let automated = pass.installed_controls(&plan, &doc).unwrap();
        let update = before.automation_updates_to(&automated).unwrap();
        assert_eq!(update.len(), 1);
        assert_eq!(update[0].owner, *key);
        assert!(update[0].owned);
        assert_eq!(update[0].parameter_id, id);
        assert!(automated.preview_values(key, id, 0.5).is_err());
        assert_eq!(
            doc.live_mixer_routing_update(&pass).unwrap().effect(),
            pass.initial()
        );
        let point = doc.automation_patch(
            snapshot.layers[0].id.clone(),
            crate::project::AutomationEdit::MovePoint {
                owner: key.clone(),
                id: id.into(),
                index: 0,
                time: 0.,
                value: 0.125,
            },
        );
        let point = doc
            .submit(ProjectOperation::Automation(point))
            .unwrap()
            .unwrap();
        let adjusted = pass.live_state(&plan, &doc).unwrap();
        let update = automated.automation_updates_to(&adjusted).unwrap();
        assert_eq!(update.len(), 1);
        assert_eq!(update[0].value, 0.125);
        doc.replay(&point.inverse).unwrap();
        doc.replay(&change.inverse).unwrap();
        let restored = pass.live_state(&plan, &doc).unwrap();
        let handback = adjusted.automation_updates_to(&restored).unwrap();
        assert_eq!(handback.len(), 1);
        assert!(!handback[0].owned);
        assert_eq!(update[0].channel, handback[0].channel);
        assert!(
            pass.live_state(&plan, &doc)
                .unwrap()
                .preview_values(key, id, 0.5)
                .is_ok()
        );

        let change = edit(
            &mut doc,
            MixerEdit::EditEffect {
                target: key.clone(),
                edits: vec![EffectEdit::Definition {
                    name: "Gain".into(),
                    inputs: 2,
                    outputs: 2,
                    modern: true,
                    code: "aout1 = ain1 * <gain>\naout2 = ain1 * <gain>".into(),
                    comments: String::new(),
                }],
            },
        );
        assert!(doc.live_mixer_routing_update(&pass).is_err());
        assert!(
            pass.installed_controls(&plan, &doc)
                .unwrap()
                .preview_values(key, id, 0.5)
                .is_err()
        );
        doc.replay(&change.inverse).unwrap();
        assert!(doc.live_mixer_routing_update(&pass).is_ok());
        edit(
            &mut doc,
            MixerEdit::DuplicateEffect {
                target: key.clone(),
            },
        );
        assert!(doc.live_mixer_routing_update(&pass).is_err());
    }
}

#[test]
fn authored_global_and_computed_channel_writers_cannot_share_a_movable_gain() {
    let mut doc = bound_gain();
    let plan = doc.to_realtime_engine_plan().unwrap();
    let pass = doc.prepare_dynamic_mixer_routing(&plan).unwrap();
    let writer = plan
        .controls
        .iter()
        .find(|c| c.parameter_id == "master-post-gain")
        .unwrap();
    let owner = doc.instrument_targets().remove(0);
    let original = owner.text.unwrap();
    for write in [
        format!("{} = 0.125", writer.channel),
        format!("chnset 0.125, \"{}\"", writer.channel),
        "Sname sprintf \"%s%d\", \"gk_\", 1\nchnset 0.125, Sname".to_owned(),
    ] {
        let patch = doc.patch(
            None,
            ProjectEdit {
                instrument: Some(InstrumentEdit {
                    target: owner.id.clone(),
                    text: original.replace("blueMixerOut", &format!("{write}\nblueMixerOut")),
                    ..Default::default()
                }),
                ..Default::default()
            },
        );
        let change = doc.submit(ProjectOperation::Text(patch)).unwrap().unwrap();
        assert!(doc.live_mixer_routing_update(&pass).is_err());
        let current = pass.installed_controls(&plan, &doc).unwrap();
        assert!(
            current
                .preview_values(&writer.owner, &writer.parameter_id, 0.5)
                .is_err()
        );
        let conflict = doc.to_realtime_engine_plan().unwrap();
        assert!(doc.prepare_dynamic_mixer_routing(&conflict).is_err());
        assert!(doc.prepare_live_mixer_startup(&conflict).is_err());
        doc.replay(&change.inverse).unwrap();
        assert!(
            conflict
                .running_state(&doc)
                .unwrap()
                .preview_values(&writer.owner, &writer.parameter_id, 0.5)
                .is_err()
        );
        assert!(
            pass.live_state(&plan, &doc)
                .unwrap()
                .preview_values(&writer.owner, &writer.parameter_id, 0.5)
                .is_ok()
        );
    }
}

#[test]
fn fixed_gain_checks_authored_globals_and_opcodes_without_suppressing_other_controls() {
    let baseline = bound_gain().to_realtime_engine_plan().unwrap();
    let gain_id = "master-post-gain";
    let symbol = &baseline
        .controls
        .iter()
        .find(|c| c.parameter_id == gain_id)
        .unwrap()
        .channel;
    for conflict in [false, true] {
        let global = if conflict {
            format!("{symbol} = 0.125")
        } else {
            format!("giExample init 1\n; {symbol} = 0.125")
        };
        let writer = if conflict {
            "Sname sprintf \"%s%d\", \"gk_\", 1\nchnset 0.125, Sname"
        } else {
            "kChannels = nchnls\n; chnset 0.125, Sname"
        };
        let udo = format!(
            "<opcodeList><udo><opcodeName>StudyScale</opcodeName><outTypes>a</outTypes><inTypes>a</inTypes><codeBody>aIn xin\n{writer}\nxout aIn</codeBody><comments/></udo></opcodeList>"
        );
        for (at, addition) in [
            (
                "<arrangement>",
                format!("<globalOrcSco><globalOrc>{global}</globalOrc></globalOrcSco>"),
            ),
            (
                "<instrumentText>",
                format!("<globalOrc>{global}</globalOrc>"),
            ),
            ("<arrangement>", udo.clone()),
            ("<instrumentText>", udo),
        ] {
            let xml = bound_gain_xml().replacen(at, &format!("{addition}{at}"), 1);
            let doc = load(&xml);
            let plan = doc.to_realtime_engine_plan().unwrap();
            let gain = plan
                .controls
                .iter()
                .find(|c| c.parameter_id == gain_id)
                .unwrap();
            let fixed = doc.prepare_live_mixer_startup(&plan);
            assert_eq!(fixed.is_err(), conflict, "{addition}: {fixed:?}");
            let state = plan.running_state(&doc).unwrap();
            assert_eq!(
                state.preview_values(&gain.owner, gain_id, 0.5).is_err(),
                conflict,
                "{addition}"
            );
            let fader = plan
                .controls
                .iter()
                .find(|c| c.owner != gain.owner && !c.manual_locked)
                .unwrap();
            state
                .preview_values(&fader.owner, &fader.parameter_id, fader.value)
                .unwrap();
        }
    }
}

#[test]
fn unrelated_literal_and_other_generated_channel_do_not_take_the_gain_writer() {
    let plan = bound_gain().to_realtime_engine_plan().unwrap();
    let id = "master-post-gain";
    let other = &plan
        .controls
        .iter()
        .find(|writer| writer.parameter_id != id)
        .unwrap()
        .channel;
    for code in [
        "chnset 0.125, \"my_meter\" ; independent port".to_owned(),
        format!("kOther = {other}"),
    ] {
        let xml = bound_gain_xml().replace("blueMixerOut", &format!("{code}\nblueMixerOut"));
        let doc = load(&xml);
        let plan = doc.to_realtime_engine_plan().unwrap();
        let gain = plan
            .controls
            .iter()
            .find(|writer| writer.parameter_id == id)
            .unwrap();
        assert_ne!(&gain.channel, other);
        doc.prepare_live_mixer_startup(&plan).unwrap();
        let pass = doc.prepare_dynamic_mixer_routing(&plan).unwrap();
        for state in [
            plan.running_state(&doc).unwrap(),
            pass.live_state(&plan, &doc).unwrap(),
        ] {
            let writes = state.preview_values(&gain.owner, id, 0.5).unwrap();
            assert_eq!(writes[0].channel, gain.channel);
        }
    }
}

#[test]
fn a_route_only_gain_move_keeps_the_first_control_write_and_both_history_steps() {
    let mut doc = bound_gain();
    let plan = doc.to_realtime_engine_plan().unwrap();
    let ordinary = plan.running_state(&doc).unwrap();
    let pass = doc.prepare_dynamic_mixer_routing(&plan).unwrap();
    let mut conveyed = pass.live_state(&plan, &doc).unwrap();
    let key = &pass.initial().processors[0].key;
    let writer = plan.controls.iter().find(|c| c.owner == *key).unwrap();
    let source = doc.mixer_snapshot().channels[0].id.clone();
    place(&mut doc, key, &source, MixerTap::Pre, 0);
    // The move and any route barriers carry no manual value. Compare the
    // first knob change against the original Master Post control image.
    let mut change = edit(
        &mut doc,
        MixerEdit::EditEffect {
            target: key.clone(),
            edits: vec![EffectEdit::Widget {
                edit: crate::project::BsbEdit::SetValue {
                    widget: "post-knob".into(),
                    value: 0.25,
                },
            }],
        },
    );
    let fallback = ordinary
        .update_to(&plan.running_state(&doc).unwrap())
        .unwrap();
    assert!(fallback.values.is_empty());
    assert!(fallback.deferred.is_some());
    for (step, value) in [0.25, 0.75, 0.25].into_iter().enumerate() {
        if step != 0 {
            change = doc.replay(&change.inverse).unwrap();
        }
        assert_eq!(
            change.inverse.live_edit(),
            Some(crate::project::LiveEdit::Manual)
        );
        let current = pass.installed_controls(&plan, &doc).unwrap();
        let (update, next) = conveyed.advance_to(&current).unwrap();
        assert_eq!(update.deferred, None);
        assert_eq!(update.values.len(), 1);
        let write = &update.values[0];
        assert_eq!(write.owner, writer.owner);
        assert_eq!(write.channel, writer.channel);
        assert_eq!(write.value, value);
        conveyed = next;
    }
}
