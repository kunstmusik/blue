use super::*;

const STUDY: &str = include_str!("../../../../fixtures/live-delay.blue");

fn routed_xml() -> String {
    STUDY.replace(
        "</channelList>",
        r#"</channelList><channelList list="subChannels"><channel><name>Room</name><outChannel>Master</outChannel></channel></channelList>"#,
    )
}

fn routed_study() -> ProjectDocument {
    load(&routed_xml(), "routed")
}

#[test]
fn equal_delays_keep_distinct_startup_slots_for_either_move_and_history() {
    let mut doc = routed_study();
    let xml = doc.project().unwrap().save_xml();
    let disk = doc.to_disk_csd().unwrap();
    let plan = doc.to_realtime_engine_plan().unwrap();
    let fixed = doc.prepare_live_mixer_startup(&plan).unwrap();
    let routed = doc.prepare_live_mixer_routing(&plan).unwrap();
    let base = fixed.initial();
    assert_eq!(base, routed.initial());
    let [left, gain, right] = base.processors.as_slice() else {
        panic!()
    };
    assert_ne!(left.key, right.key);
    assert!(left.stateful.is_some());
    assert_eq!(left.stateful, right.stateful);
    assert!(!left.matches_owner(right));
    assert_eq!(gain.lanes.map(|lane| lane.gain), [0.5, 0.25]);
    assert_eq!(left.cold_definition(), right.cold_definition());
    for live in [&fixed.csd_text, &routed.csd_text] {
        for slot in [0, 2] {
            for instruction in [
                format!("blueWarm[{slot}] create opcoderef(\"blueEffect{slot}\")"),
                format!("init blueWarm[{slot}],"),
            ] {
                assert_eq!(live.matches(&instruction).count(), 1, "{instruction}");
            }
        }
        assert_eq!(live.matches("blueWarm:Opcode[] init 3").count(), 1);
        assert!(live.contains("blueWarm[1] create opcoderef(\"blueMixerWarmStage1\")"));
        assert_eq!(live.matches("init blueWarm[").count(), 3);
        assert_eq!(live.matches("perf blueWarm[kMixEntry],").count(), 1);
        assert!(!live.contains("if kMixEntry == "));
        assert!(live.contains(";@blue-live-mixer-site 0 1 2\n"));
    }
    assert!(!plan.playback.csd_text.contains("blueWarm"));
    assert!(!disk.contains("blueWarm"));
    assert_eq!(doc.project().unwrap().save_xml(), xml);

    for (owner, index, from) in [(left, 2, 0), (right, 1, 2)] {
        let change = edit(
            &mut doc,
            MixerEdit::MoveEntry {
                target: owner.key.clone(),
                tap: MixerTap::Post,
                index,
            },
        );
        let mut expected = base.clone();
        expected.processors.swap(from, 1);
        let check = |doc: &ProjectDocument, expected: &LiveMixerCandidate| {
            assert_eq!(&doc.live_mixer_candidate(&fixed).unwrap(), expected);
            let projection = doc.live_mixer_routing_update(&routed).unwrap();
            assert!(!projection.retain_effect());
            assert_eq!(projection.effect(), expected);
        };
        check(&doc, &expected);
        assert_ne!(doc.to_disk_csd().unwrap(), disk);
        let reopened = load(&doc.project().unwrap().save_xml(), "reopened");
        assert_eq!(reopened.to_disk_csd().unwrap(), doc.to_disk_csd().unwrap());
        assert!(reopened.live_mixer_candidate(&fixed).is_err());
        let undo = doc.replay(&change.inverse).unwrap();
        check(&doc, base);
        let redo = doc.replay(&undo.inverse).unwrap();
        check(&doc, &expected);
        doc.replay(&redo.inverse).unwrap();
        assert_eq!(doc.to_disk_csd().unwrap(), disk);
    }
}

#[test]
fn retiring_an_owner_and_adding_a_copy_cannot_disguise_a_definition_edit() {
    let mut doc = routed_study();
    let plan = doc.to_realtime_engine_plan().unwrap();
    let fixed = doc.prepare_live_mixer_startup(&plan).unwrap();
    let routed = doc.prepare_live_mixer_routing(&plan).unwrap();
    let base = fixed.initial();
    let key = base.processors[0].key.clone();
    let op = |target, index| MixerEdit::MoveEntry {
        target,
        tap: MixerTap::Post,
        index,
    };
    let before = doc.revision();
    let stale = doc.mixer_patch(op(key.clone(), 2));
    assert!(
        doc.submit(ProjectOperation::Mixer(doc.mixer_patch(op(key.clone(), 1))))
            .unwrap()
            .is_none()
    );
    assert!(
        doc.submit(ProjectOperation::Mixer(
            doc.mixer_patch(op("missing".into(), 0))
        ))
        .is_err()
    );
    assert_eq!(doc.revision(), before);
    let mut duplicate = base.clone();
    duplicate.processors[0] = duplicate.processors[2].clone();
    assert!(!duplicate.preserves_stateful_owners(base));
    let code = delay_code();
    let undo = edit(
        &mut doc,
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
    );
    assert!(doc.live_mixer_candidate(&fixed).is_err());
    assert!(
        doc.live_mixer_routing_update(&routed)
            .unwrap()
            .retain_effect()
    );
    assert!(doc.to_disk_csd().is_ok());
    doc.replay(&undo.inverse).unwrap();
    assert_eq!(doc.live_mixer_candidate(&fixed).unwrap(), *base);
    assert!(doc.submit(ProjectOperation::Mixer(stale)).is_err());
    let removed = edit(
        &mut doc,
        MixerEdit::RemoveEntry {
            target: key.clone(),
        },
    );
    let remaining = doc.live_mixer_candidate(&fixed).unwrap();
    assert_eq!(remaining.processors, base.processors[1..]);
    let projected = doc.live_mixer_routing_update(&routed).unwrap();
    assert!(!projected.retain_effect());
    assert_eq!(projected.effect(), &remaining);
    let added = add(&mut doc, MixerTap::Post, code);
    let replacement = doc.live_mixer_candidate(&fixed).unwrap();
    let copy = &replacement.processors[2];
    assert_ne!(copy.key, key);
    assert_eq!(copy.stateful, base.processors[0].stateful);
    assert_eq!(
        doc.live_mixer_routing_update(&routed).unwrap().effect(),
        &replacement
    );
    doc.replay(&added.inverse).unwrap();
    doc.replay(&removed.inverse).unwrap();
    assert_eq!(doc.live_mixer_candidate(&fixed).unwrap(), *base);
}

#[test]
fn only_bounded_closed_stereo_delay_definitions_qualify() {
    let altered = STUDY.replacen("ain1 + aRight * 0.5, 0.04", "ain1+aRight*0.375, 0.125", 1);
    let doc = load(&altered, "asymmetric");
    let startup = doc
        .prepare_live_mixer_startup(&doc.to_realtime_engine_plan().unwrap())
        .unwrap();
    let owners = &startup.initial().processors;
    assert_ne!(owners[0].stateful, owners[2].stateful);
    for (pattern, replacement) in [
        ("0.5, 0.04", "1, 0.04"),
        ("0.5, 0.04", "0.5, 0.0001"),
        ("0.5, 0.04", "0.5, 2"),
        ("0.5, 0.04", "gkControl, 0.04"),
        ("aTapL delay", "aTapL myDelay"),
        ("aLeft = aTapL", "aLeft = aTapL\ngkSideEffect = 1"),
        ("aRight *", "aLeft *"),
        (
            "<name>Gain</name><enabled>true",
            "<name>Gain</name><enabled>false",
        ),
    ] {
        let doc = load(&STUDY.replacen(pattern, replacement, 1), "unsupported");
        let plan = doc.to_realtime_engine_plan().unwrap();
        assert!(
            doc.prepare_live_mixer_startup(&plan).is_err(),
            "{replacement}"
        );
        assert!(!doc.to_disk_csd().unwrap().contains("blueWarm"));
    }
}

#[test]
fn startup_slots_are_independent_of_pre_and_reject_later_layout_changes() {
    let mut doc = load(&manual_pre_study(), "both");
    let code = delay_code();
    add(&mut doc, MixerTap::Post, code);
    let plan = doc.to_realtime_engine_plan().unwrap();
    let fixed = doc.prepare_live_mixer_startup(&plan).unwrap();
    assert!(
        fixed
            .csd_text
            .contains("blueWarm[1] create opcoderef(\"blueEffect2\")")
    );
    for change in [
        blue_data::project::ProjectPropertiesEdit {
            ksmps: Some("32".into()),
            ..Default::default()
        },
        blue_data::project::ProjectPropertiesEdit {
            sample_rate: Some("48000".into()),
            ..Default::default()
        },
        blue_data::project::ProjectPropertiesEdit {
            channels: Some("4".into()),
            ..Default::default()
        },
    ] {
        let patch = doc.project_properties_patch(change);
        let edit = doc
            .submit(ProjectOperation::ProjectProperties(patch))
            .unwrap()
            .unwrap();
        assert!(doc.live_mixer_candidate(&fixed).is_err());
        doc.replay(&edit.inverse).unwrap();
        assert_eq!(doc.live_mixer_candidate(&fixed).unwrap(), *fixed.initial());
    }
}

#[test]
fn bypass_and_restore_reuse_both_delay_and_gain_owners() {
    let mut doc = routed_study();
    let plan = doc.to_realtime_engine_plan().unwrap();
    let fixed = doc.prepare_live_mixer_startup(&plan).unwrap();
    let routed = doc.prepare_live_mixer_routing(&plan).unwrap();
    for (slot, owner) in fixed.initial().processors.iter().enumerate() {
        let bypass = edit(
            &mut doc,
            MixerEdit::SetEntryEnabled {
                target: owner.key.clone(),
                enabled: false,
            },
        );
        let mut expected = fixed.initial().clone();
        expected.processors[slot].enabled = false;
        assert_eq!(doc.live_mixer_candidate(&fixed).unwrap(), expected);
        let update = doc.live_mixer_routing_update(&routed).unwrap();
        assert!(!update.retain_effect());
        assert_eq!(update.effect(), &expected);
        let inactive = doc.to_realtime_engine_plan().unwrap();
        assert!(doc.prepare_live_mixer_startup(&inactive).is_err());
        assert!(doc.prepare_live_mixer_routing(&inactive).is_err());
        doc.replay(&bypass.inverse).unwrap();
        assert_eq!(&doc.live_mixer_candidate(&fixed).unwrap(), fixed.initial());
        assert_eq!(
            doc.live_mixer_routing_update(&routed).unwrap().effect(),
            routed.initial()
        );
    }
}

#[test]
fn instrument_dependencies_cannot_bind_live_delays_to_ordinals_or_shadow_them() {
    use blue_data::project::{InstrumentEdit, ProjectEdit};

    let mut doc = routed_study();
    let plan = doc.to_realtime_engine_plan().unwrap();
    let fixed = doc.prepare_live_mixer_startup(&plan).unwrap();
    let routed = doc.prepare_live_mixer_routing(&plan).unwrap();
    let voice = doc.instrument_targets().remove(0);
    let body = voice.text.unwrap();
    let call = body.replace(
        "blueMixerOut aPulse + aWitness, aPulse * 0.5 - aWitness",
        "aL, aR = blueEffect0(aPulse + aWitness, aPulse * 0.5 - aWitness)\nblueMixerOut aL, aR",
    );
    assert_ne!(call, body);
    for (text, global) in [
        (call, ""),
        (
            format!(
                "Sname strcat \"blue\", \"Effect0\"\nhand:OpcodeDef = opcoderef(Sname)\n{body}"
            ),
            "",
        ),
        (
            format!("Sname strcat \"blue\", \"Effect0\"\nhand = opcoderef(Sname)\n{body}"),
            "",
        ),
        (
            body.clone(),
            "opcode delay, a, ai\naIn, iTime xin\nxout aIn\nendop",
        ),
        (
            body,
            "opcode blueEffect1, aa, aa\naL, aR xin\nxout aL, aR\nendop",
        ),
    ] {
        let patch = doc.patch(
            None,
            ProjectEdit {
                instrument: Some(InstrumentEdit {
                    target: voice.id.clone(),
                    text,
                    global_orc: Some(global.into()),
                    ..Default::default()
                }),
                ..Default::default()
            },
        );
        let edit = doc.submit(ProjectOperation::Text(patch)).unwrap().unwrap();
        let fresh = doc.to_realtime_engine_plan().unwrap();
        assert!(doc.prepare_live_mixer_startup(&fresh).is_err());
        assert!(doc.prepare_live_mixer_routing(&fresh).is_err());
        assert!(doc.live_mixer_candidate(&fixed).is_err());
        assert!(
            doc.live_mixer_routing_update(&routed)
                .unwrap()
                .retain_effect()
        );
        doc.replay(&edit.inverse).unwrap();
        assert_eq!(&doc.live_mixer_candidate(&fixed).unwrap(), fixed.initial());
    }

    let xml = routed_xml().replacen("</instrumentText>",
        "</instrumentText><opcodeList><udo><opcodeName>delay</opcodeName><outTypes>a</outTypes><inTypes>ai</inTypes><codeBody>aIn, iTime xin\nxout aIn</codeBody></udo></opcodeList>", 1);
    let merged = load(&xml, "merged");
    let fresh = merged.to_realtime_engine_plan().unwrap();
    assert!(merged.prepare_live_mixer_startup(&fresh).is_err());
    assert!(merged.prepare_live_mixer_routing(&fresh).is_err());
}

#[test]
fn editing_the_compiled_definition_cannot_reuse_its_original_owners() {
    let doc = load(&routed_xml(), "edited-delay");
    let plan = doc.to_realtime_engine_plan().unwrap();
    let mut fixed = doc.prepare_live_mixer_startup(&plan).unwrap();
    let mut routed = doc.prepare_live_mixer_routing(&plan).unwrap();
    let json = serde_json::to_value(&plan).unwrap();
    assert!(json.get("stockMixerSource").is_none() && json.get("stock_mixer_source").is_none());
    let mut changed = plan.clone();
    let alter = |text: &mut String| {
        let start = text.find("0.04").unwrap();
        text.replace_range(start..start + 4, "0.08");
    };
    alter(&mut changed.playback.csd_text);
    assert!(doc.prepare_live_mixer_startup(&changed).is_err());
    assert!(doc.prepare_live_mixer_routing(&changed).is_err());
    assert!(!fixed.matches_plan(&changed));
    assert!(!routed.matches_plan(&changed));
    let other = load(&routed_xml().replace("0.04", "0.08"), "other");
    let other_plan = other.to_realtime_engine_plan().unwrap();
    assert!(other.prepare_live_mixer_startup(&other_plan).is_ok());
    assert_ne!(other_plan.playback.csd_text, plan.playback.csd_text);
    changed.playback = other_plan.playback;
    assert!(doc.prepare_live_mixer_startup(&changed).is_err());
    assert!(doc.prepare_live_mixer_routing(&changed).is_err());
    assert!(!fixed.matches_plan(&changed));
    assert!(!routed.matches_plan(&changed));
    assert!(fixed.matches_plan(&plan) && routed.matches_plan(&plan));
    alter(&mut fixed.csd_text);
    alter(&mut routed.csd_text);
    assert!(!fixed.matches_plan(&plan));
    assert!(!routed.matches_plan(&plan));
}

#[test]
fn audio_file_postprocessing_must_not_depend_on_an_effect_ordinal() {
    let xml = routed_xml().replacen("<score>", r#"<soundObjectLibrary><soundObject type="blue.soundObject.AudioFile"><soundFileName>silent.wav</soundFileName><csoundPostCode>aL, aR blueEffect0 aL, aR</csoundPostCode></soundObject></soundObjectLibrary><score>"#,1);
    for (source, ok) in [(xml.replace("blueEffect0", "process"), true), (xml, false)] {
        let doc = load(&source, "audio-post");
        let plan = doc.to_realtime_engine_plan().unwrap();
        assert_eq!(doc.prepare_live_mixer_startup(&plan).is_ok(), ok);
        assert_eq!(doc.prepare_live_mixer_routing(&plan).is_ok(), ok);
    }
}

/// Keep the exact same voices, clock and strip layout as the warm study.
fn empty_study() -> ProjectDocument {
    let mut xml = routed_xml();
    let start = xml.find("<effect>").unwrap();
    let end = xml[start..].find("</effectsChain>").unwrap() + start;
    xml.replace_range(start..end, "");
    load(&xml, "empty")
}

fn delay_code() -> &'static str {
    STUDY
        .split_once("<code>")
        .unwrap()
        .1
        .split_once("</code>")
        .unwrap()
        .0
}

#[test]
fn empty_rack_admits_a_private_cross_feedback_instrument_and_replays_the_same_authored_entry() {
    let mut doc = empty_study();
    let plan = doc.to_realtime_engine_plan().unwrap();
    let fixed = doc.prepare_live_mixer_startup(&plan).unwrap();
    let routed = doc.prepare_live_mixer_routing(&plan).unwrap();
    assert_eq!(fixed.cold_delay_layout(), Some((48_000, 64)));
    assert_eq!(routed.cold_delay_layout(), fixed.cold_delay_layout());
    assert!(!fixed.csd_text.contains("blueWarm"));
    let before = doc.to_disk_csd().unwrap();
    let code = delay_code().replacen("0.5, 0.04", "0.3750, 0.1250", 1);
    let insert = add(&mut doc, MixerTap::Post, &code);
    let owner = gain(doc.live_mixer_candidate(&fixed).unwrap());
    let projected = doc.live_mixer_routing_update(&routed).unwrap();
    assert!(!projected.retain_effect());
    assert_eq!(projected.effect().processors, std::slice::from_ref(&owner));
    let (name, body) = owner.cold_definition().unwrap();
    assert_eq!(name, "blueRustMixerDelay");
    assert_eq!(
        body,
        concat!(
            ";@blue-live-mixer-instr-v1\n;@blue-live-mixer-body\n",
            "aLeft init 0\naRight init 0\n",
            "aTapL delay gaBlueMixerColdIn1 + aRight * 0.375, 0.125\n",
            "aTapR delay gaBlueMixerColdIn2 + aLeft * 0.5, 0.04\n",
            "aLeft = aTapL\naRight = aTapR\n",
            "gaBlueMixerColdOut1 = gaBlueMixerColdIn1 + aLeft\n",
            "gaBlueMixerColdOut2 = gaBlueMixerColdIn2 + aRight\n"
        )
    );
    let disk = doc.to_disk_csd().unwrap();
    assert_ne!(disk, before);
    assert!(!disk.contains("gaBlueMixerCold"));
    let xml = doc.project().unwrap().save_xml();
    let reopened = load(&xml, "copy");
    assert_eq!(reopened.to_disk_csd().unwrap(), disk);
    let bypass = edit(
        &mut doc,
        MixerEdit::SetEntryEnabled {
            target: owner.key.clone(),
            enabled: false,
        },
    );
    let disabled = gain(doc.live_mixer_candidate(&fixed).unwrap());
    assert!(!disabled.enabled);
    assert!(disabled.matches_owner(&owner));
    doc.replay(&bypass.inverse).unwrap();
    let redo = doc.replay(&insert.inverse).unwrap();
    assert_eq!(doc.live_mixer_candidate(&fixed).unwrap(), *fixed.initial());
    assert_eq!(doc.to_disk_csd().unwrap(), before);
    doc.replay(&redo.inverse).unwrap();
    assert_eq!(gain(doc.live_mixer_candidate(&fixed).unwrap()), owner);
    assert_eq!(doc.project().unwrap().save_xml(), xml);
}

#[test]
fn a_cold_delay_must_match_the_original_clock_and_the_original_opcode_environment() {
    use blue_data::project::{InstrumentEdit, ProjectEdit, ProjectPropertiesEdit};
    let mut doc = empty_study();
    let voice = doc.instrument_targets().remove(0);
    let patch = doc.patch(
        None,
        ProjectEdit {
            instrument: Some(InstrumentEdit {
                target: voice.id,
                text: voice.text.unwrap(),
                global_orc: Some("opcode delay, a, ai\naIn, iTime xin\nxout aIn\nendop".into()),
                ..Default::default()
            }),
            ..Default::default()
        },
    );
    let edit = doc.submit(ProjectOperation::Text(patch)).unwrap().unwrap();
    let shadow = doc.to_realtime_engine_plan().unwrap();
    let blocked = doc.prepare_live_mixer_startup(&shadow).unwrap();
    let blocked_routes = doc.prepare_live_mixer_routing(&shadow).unwrap();
    assert_eq!(blocked.cold_delay_layout(), None);
    doc.replay(&edit.inverse).unwrap();
    let plan = doc.to_realtime_engine_plan().unwrap();
    let fixed = doc.prepare_live_mixer_startup(&plan).unwrap();
    let routed = doc.prepare_live_mixer_routing(&plan).unwrap();
    add(&mut doc, MixerTap::Post, delay_code());
    assert!(doc.live_mixer_candidate(&blocked).is_err());
    assert!(
        doc.live_mixer_routing_update(&blocked_routes)
            .unwrap()
            .retain_effect()
    );
    for change in [
        ProjectPropertiesEdit {
            sample_rate: Some("44100".into()),
            ..Default::default()
        },
        ProjectPropertiesEdit {
            ksmps: Some("32".into()),
            ..Default::default()
        },
    ] {
        let patch = doc.project_properties_patch(change);
        let edit = doc
            .submit(ProjectOperation::ProjectProperties(patch))
            .unwrap()
            .unwrap();
        assert!(doc.live_mixer_candidate(&fixed).is_err());
        assert!(
            doc.live_mixer_routing_update(&routed)
                .unwrap()
                .retain_effect()
        );
        doc.replay(&edit.inverse).unwrap();
        assert!(doc.live_mixer_candidate(&fixed).is_ok());
        assert!(
            !doc.live_mixer_routing_update(&routed)
                .unwrap()
                .retain_effect()
        );
    }
}

#[test]
fn an_unpublished_or_initially_disabled_delay_does_not_freeze_its_definition() {
    for disabled in [false, true] {
        let mut doc = empty_study();
        let plan = doc.to_realtime_engine_plan().unwrap();
        let fixed = doc.prepare_live_mixer_startup(&plan).unwrap();
        let routed = doc.prepare_live_mixer_routing(&plan).unwrap();
        add(&mut doc, MixerTap::Post, delay_code());
        let target = gain(doc.live_mixer_candidate(&fixed).unwrap()).key;
        if disabled {
            edit(
                &mut doc,
                MixerEdit::SetEntryEnabled {
                    target: target.clone(),
                    enabled: false,
                },
            );
        }
        // UI comparison runs before delivery. Neither this comparison nor
        // admitting an initially disabled entry creates a sounding owner.
        let a = doc.live_mixer_routing_update(&routed).unwrap();
        assert!(!a.retain_effect());
        edit(
            &mut doc,
            MixerEdit::EditEffect {
                target: target.clone(),
                edits: vec![EffectEdit::Definition {
                    name: "Delay".into(),
                    inputs: 2,
                    outputs: 2,
                    modern: true,
                    code: delay_code().replace("0.04", "0.08"),
                    comments: String::new(),
                }],
            },
        );
        if disabled {
            assert!(
                !doc.live_mixer_routing_update(&routed)
                    .unwrap()
                    .retain_effect()
            );
            edit(
                &mut doc,
                MixerEdit::SetEntryEnabled {
                    target,
                    enabled: true,
                },
            );
        }
        let b = doc.live_mixer_routing_update(&routed).unwrap();
        assert!(!b.retain_effect());
        assert_eq!(b.effect(), &doc.live_mixer_candidate(&fixed).unwrap());
        assert_ne!(
            a.effect().processors[0].stateful,
            b.effect().processors[0].stateful
        );
        assert!(!b.effect().preserves_stateful_owners(a.effect()));
    }
}

#[test]
fn startup_capacity_includes_disabled_ordinals_and_a_late_delay() {
    let xml = routed_xml();
    let (header, rack) = xml.split_once("<effectsChain bin=\"post\">").unwrap();
    let (inserts, tail) = rack.split_once("</effectsChain>").unwrap();
    let mut bodies = inserts.split("<effect>").skip(1).map(|part| {
        format!(
            "<effect>{}</effect>",
            part.split_once("</effect>").unwrap().0
        )
    });
    let delay = bodies.next().unwrap();
    let gain = bodies.next().unwrap();
    let project = |entries: &str| {
        load(
            &format!("{header}<effectsChain bin=\"post\">{entries}</effectsChain>{tail}"),
            "capacity",
        )
    };
    let doc = project(&(gain.repeat(47) + &delay));
    let plan = doc.to_realtime_engine_plan().unwrap();
    let fixed = doc.prepare_live_mixer_startup(&plan).unwrap();
    let routed = doc.prepare_live_mixer_routing(&plan).unwrap();
    assert_eq!(fixed.initial(), routed.initial());
    assert_eq!(fixed.initial().processors.len(), 48);
    assert!(fixed.initial().processors[47].stateful.is_some());
    assert!(
        fixed
            .initial()
            .matches_delay_layout(fixed.cold_delay_layout())
    );
    assert!(!fixed.initial().matches_delay_layout(None));
    for csd in [&fixed.csd_text, &routed.csd_text] {
        assert_eq!(
            csd.matches("blueWarm[47] create opcoderef(\"blueEffect47\")")
                .count(),
            1
        );
        assert_eq!(csd.matches("init blueWarm[47],").count(), 1);
        assert_eq!(csd.matches("perf blueWarm[kMixEntry],").count(), 1);
    }
    let disabled = gain.replace("<enabled>true", "<enabled>false");
    let limit = blue_data::project::MAX_LIVE_MIXER_PROCESSORS;
    let entries = disabled.repeat(limit - 1) + &gain;
    let doc = project(&entries);
    let plan = doc.to_realtime_engine_plan().unwrap();
    let fixed = doc.prepare_live_mixer_startup(&plan).unwrap();
    assert_eq!(fixed.initial().processors.len(), 1024);
    assert!(fixed.csd_text.contains(";@blue-live-mixer-site 1023\n"));
    assert!(
        project(&(entries + &disabled))
            .live_master_rack()
            .unwrap_err()
            .message
            .contains("1024")
    );
}
