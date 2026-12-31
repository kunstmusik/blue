use super::*;
use blue_data::project::{EditError, InstrumentEdit, ProjectEdit, ProjectOpcodeEdit};

const STUDY: &str = include_str!("../../../../fixtures/live-private-gain.blue");

fn change(target: &str, id: &str, body: &str) -> MixerEdit {
    MixerEdit::EditEffect {
        target: target.into(),
        edits: vec![EffectEdit::Opcode {
            edit: ProjectOpcodeEdit::Edit {
                id: id.into(),
                code: Some(body.into()),
                name: None,
                inputs: None,
                out_types: None,
                comments: None,
            },
        }],
    }
}

#[test]
fn isolated_body_change_replaces_only_the_numeric_gain() {
    let mut doc = load(STUDY, "private-gain");
    let plan = doc.to_realtime_engine_plan().unwrap();
    let fixed = doc.prepare_live_mixer_startup(&plan).unwrap();
    let routed = doc.prepare_live_mixer_routing(&plan).unwrap();
    let owner = gain(fixed.initial().clone());
    let key = &owner.key;
    assert_eq!(owner.lanes.map(|lane| lane.gain), [0.5; 2]);
    let id = doc.effect_opcode_state(key).unwrap().opcodes[0].id.clone();
    let saved = doc.history_state();
    let operation = doc.mixer_patch(change(key, &id, "aValue xin\nxout aValue * 0.25"));
    let accepted = doc
        .submit(ProjectOperation::Mixer(operation.clone()))
        .unwrap()
        .unwrap();
    assert_eq!(accepted.inverse.live_edit(), Some(LiveEdit::MixerEffects));
    assert_eq!(
        doc.submit(ProjectOperation::Mixer(operation)).unwrap_err(),
        EditError::StaleRevision
    );
    let candidate = doc.live_mixer_candidate(&fixed).unwrap();
    let update = doc.live_mixer_routing_update(&routed).unwrap();
    assert!(!update.retain_effect());
    assert_eq!(update.effect(), &candidate);
    let next = gain(candidate.clone());
    assert_eq!(owner.key, next.key);
    assert_eq!(next.lanes.map(|lane| lane.gain), [0.25; 2]);
    let (_, source) = next.cold_definition().unwrap();
    assert!(!source.contains("ScalePost") && !source.contains("aValue"));
    assert_eq!(source.matches("* 0.25").count(), 2);
    let xml = doc.project().unwrap().checked_save_xml().unwrap();
    let copy = load(&xml, "private-gain-reopened");
    assert_eq!(doc.to_disk_csd().unwrap(), copy.to_disk_csd().unwrap());
    assert!(copy.to_disk_csd().unwrap().contains("xout aValue * 0.25"));
    assert!(copy.live_mixer_candidate(&fixed).is_err());
    let redo = doc.replay(&accepted.inverse).unwrap();
    assert_eq!(doc.history_state(), saved);
    assert_eq!(&doc.live_mixer_candidate(&fixed).unwrap(), fixed.initial());
    doc.replay(&redo.inverse).unwrap();
    assert_eq!(doc.live_mixer_candidate(&fixed).unwrap(), candidate);
    assert_eq!(doc.effect_opcode_state(key).unwrap().opcodes[0].id, id);
    let refused = edit(
        &mut doc,
        change(key, &id, "aValue xin\nxout aValue * 0.25 + 0.1"),
    );
    assert!(doc.live_mixer_candidate(&fixed).is_err());
    assert!(
        doc.live_mixer_routing_update(&routed)
            .unwrap()
            .retain_effect()
    );
    doc.replay(&refused.inverse).unwrap();
    assert_eq!(doc.live_mixer_candidate(&fixed).unwrap(), candidate);
}

#[test]
fn no_private_replacement_for_a_shared_controlled_or_ambiguous_body() {
    for xml in [
        STUDY.replace("aTone poscil", "Sname sprintf &quot;Scale%s&quot;, &quot;Post&quot;\niRef = opcoderef(Sname)\naTone poscil"),
        STUDY.replace("aTone poscil", "Sname sprintf &quot;Scale%s&quot;, &quot;Post&quot;\niRef OpcodeDef Sname\naTone poscil"),
        STUDY.replace("aTone poscil", "aOther ScalePost aTone\naTone poscil"),
        STUDY.replace("aout2 ScalePost ain2", "aout2 ScalePost ain1"),
        STUDY.replace("xout aValue * 0.5", "xout aValue * 0.5\nxout aValue"),
        STUDY.replace("xout aValue * 0.5", "xout aValue * 1.25"),
        STUDY.replace("xout aValue * 0.5", "xout aValue * NaN"),
        STUDY.replace("xout aValue * 0.5", "xout aValue * &lt;gain&gt;"),
        STUDY.replace("</effect>", r#"<parameterList><parameter name="gain" uniqueId="gain" min="0" max="1" value="0.25" automationEnabled="true"/></parameterList></effect>"#),
        STUDY.replace("<outTypes>a</outTypes>", "<outTypes>k</outTypes>"),
        STUDY.replace("<arrangement>", "<globalOrcSco><globalOrc>#include &quot;unknown.orc&quot;</globalOrc></globalOrcSco><arrangement>"),
    ] {
        let document = load(&xml, "unsupported");
        assert!(document.live_master_rack().is_err(), "{xml}");
    }
}

#[test]
fn cold_audio_globals_are_private_at_startup_and_during_an_edit() {
    let mut doc = load(STUDY, "private-bus");
    let plan = doc.to_realtime_engine_plan().unwrap();
    let fixed = doc.prepare_live_mixer_startup(&plan).unwrap();
    let routed = doc.prepare_live_mixer_routing(&plan).unwrap();
    let voice = doc.instrument_targets().remove(0);
    let patch = doc.patch(
        None,
        ProjectEdit {
            instrument: Some(InstrumentEdit {
                target: voice.id,
                text: format!(
                    "gaBlueMixerColdOut1_0 init 0\naLeak = gaBlueMixerColdOut1_0\n{}",
                    voice.text.unwrap()
                ),
                ..Default::default()
            }),
            ..Default::default()
        },
    );
    let changed = doc.submit(ProjectOperation::Text(patch)).unwrap().unwrap();
    assert!(doc.live_mixer_candidate(&fixed).is_err());
    assert!(
        doc.live_mixer_routing_update(&routed)
            .unwrap()
            .retain_effect()
    );
    let conflict = doc.to_realtime_engine_plan().unwrap();
    assert!(doc.prepare_live_mixer_startup(&conflict).is_err());
    assert!(doc.prepare_live_mixer_routing(&conflict).is_err());
    doc.replay(&changed.inverse).unwrap();
    assert!(doc.live_mixer_candidate(&fixed).is_ok());
    assert!(
        !doc.live_mixer_routing_update(&routed)
            .unwrap()
            .retain_effect()
    );
}

#[test]
fn successive_unavailable_bodies_each_wait_for_play_and_a_supported_body_recovers() {
    let mut doc = load(STUDY, "private-wait");
    let plan = doc.to_realtime_engine_plan().unwrap();
    let routing = doc.prepare_live_mixer_routing(&plan).unwrap();
    let target = gain(
        doc.prepare_live_mixer_startup(&plan)
            .unwrap()
            .initial()
            .clone(),
    )
    .key;
    let opcode = doc.effect_opcode_state(&target).unwrap().opcodes[0]
        .id
        .clone();
    let mut prior = routing.installed_controls(&plan, &doc).unwrap();
    for (expression, waits) in [("0.25 + 0.1", true), ("0.25 + 0.2", true), ("0.75", false)] {
        edit(
            &mut doc,
            change(
                &target,
                &opcode,
                &format!("aValue xin\nxout aValue * {expression}"),
            ),
        );
        let next = routing.installed_controls(&plan, &doc).unwrap();
        assert_eq!(
            prior.update_to(&next).unwrap().deferred.is_some(),
            waits,
            "{expression}"
        );
        assert_eq!(
            doc.live_mixer_routing_update(&routing)
                .unwrap()
                .retain_effect(),
            waits
        );
        assert!(next.update_to(&next).unwrap().deferred.is_none());
        prior = next;
    }
}

#[test]
fn private_gain_requires_original_stock_and_companion_code() {
    let doc = load(STUDY, "private-gain");
    let plan = doc.to_realtime_engine_plan().unwrap();
    let mut fixed = doc.prepare_live_mixer_startup(&plan).unwrap();
    let mut routed = doc.prepare_live_mixer_routing(&plan).unwrap();
    let substitute = |text: &mut String| {
        let at = text.find("aValue * 0.5").unwrap() + "aValue * ".len();
        text.replace_range(at..at + 3, "0.9");
    };
    let mut altered = plan.clone();
    substitute(&mut altered.playback.csd_text);
    assert!(doc.prepare_live_mixer_startup(&altered).is_err());
    assert!(doc.prepare_live_mixer_routing(&altered).is_err());
    assert!(!fixed.matches_plan(&altered));
    assert!(!routed.matches_plan(&altered));
    assert!(fixed.matches_plan(&plan) && routed.matches_plan(&plan));
    substitute(&mut fixed.csd_text);
    substitute(&mut routed.csd_text);
    assert!(!fixed.matches_plan(&plan));
    assert!(!routed.matches_plan(&plan));

    let closed = STUDY.replace("</name><enabled>true", "</name><enabled>false");
    let doc = load(&closed, "closed-private-gain");
    let plan = doc.to_realtime_engine_plan().unwrap();
    assert!(doc.prepare_live_mixer_startup(&plan).is_err());
    assert!(doc.prepare_live_mixer_routing(&plan).is_err());
}

#[test]
fn pasted_gain_needs_a_new_play_even_if_a_conflict_has_since_disappeared() {
    let mut doc = load(STUDY, "private-paste");
    let plan = doc.to_realtime_engine_plan().unwrap();
    let original = doc.prepare_live_mixer_startup(&plan).unwrap();
    let original_routes = doc.prepare_live_mixer_routing(&plan).unwrap();
    let target = gain(original.initial().clone()).key;
    let effect = doc.copy_effect(&target).unwrap();
    let channel = doc
        .mixer_channel_id_at(MixerChannelKind::Master, None)
        .unwrap();
    let removed = edit(&mut doc, MixerEdit::RemoveEntry { target });
    let empty = doc.to_realtime_engine_plan().unwrap();
    let fixed = doc.prepare_live_mixer_startup(&empty).unwrap();
    let routed = doc.prepare_live_mixer_routing(&empty).unwrap();

    let voice = doc.instrument_targets().remove(0);
    let patch = doc.patch(
        None,
        ProjectEdit {
            instrument: Some(InstrumentEdit {
                target: voice.id,
                text: voice.text.unwrap(),
                global_orc: Some("opcode ScalePost, a, a\naIn xin\nxout aIn\nendop".into()),
                ..Default::default()
            }),
            ..Default::default()
        },
    );
    let conflict = doc.submit(ProjectOperation::Text(patch)).unwrap().unwrap();
    let shadow = doc.to_realtime_engine_plan().unwrap();
    let blocked = doc.prepare_live_mixer_startup(&shadow).unwrap();
    let blocked_routes = doc.prepare_live_mixer_routing(&shadow).unwrap();
    doc.replay(&conflict.inverse).unwrap();
    let pasted = edit(
        &mut doc,
        MixerEdit::PasteEffect {
            channel,
            tap: MixerTap::Post,
            after: None,
            effect,
        },
    );
    let copy = gain(doc.live_master_rack().unwrap());
    assert_ne!(copy.key, original.initial().processors[0].key);
    for startup in [&original, &fixed, &blocked] {
        assert!(doc.live_mixer_candidate(startup).is_err());
    }
    for startup in [&original_routes, &routed, &blocked_routes] {
        assert!(
            doc.live_mixer_routing_update(startup)
                .unwrap()
                .retain_effect()
        );
    }
    let fresh = doc.to_realtime_engine_plan().unwrap();
    assert_eq!(
        gain(
            doc.prepare_live_mixer_startup(&fresh)
                .unwrap()
                .initial()
                .clone()
        ),
        copy
    );
    doc.replay(&pasted.inverse).unwrap();
    doc.replay(&removed.inverse).unwrap();
    assert_eq!(
        &doc.live_mixer_candidate(&original).unwrap(),
        original.initial()
    );
    assert!(
        !doc.live_mixer_routing_update(&original_routes)
            .unwrap()
            .retain_effect()
    );
}

#[test]
fn same_effect_and_signature_cannot_replace_the_startup_opcode_identity() {
    use blue_data::project::ProjectOpcodeStyle;
    let mut doc = load(STUDY, "private-replaced");
    let plan = doc.to_realtime_engine_plan().unwrap();
    let fixed = doc.prepare_live_mixer_startup(&plan).unwrap();
    let routed = doc.prepare_live_mixer_routing(&plan).unwrap();
    let target = gain(fixed.initial().clone()).key;
    let id = doc.effect_opcode_state(&target).unwrap().opcodes[0]
        .id
        .clone();
    let body = |code: &str| EffectEdit::Definition {
        name: "Post gain".into(),
        inputs: 2,
        outputs: 2,
        modern: false,
        code: code.into(),
        comments: String::new(),
    };
    let opcode = |edit| EffectEdit::Opcode { edit };
    let update = |edits| MixerEdit::EditEffect {
        target: target.clone(),
        edits,
    };
    edit(&mut doc, update(vec![body("aout1 = ain1\naout2 = ain2")]));
    edit(
        &mut doc,
        update(vec![opcode(ProjectOpcodeEdit::Remove { id: id.clone() })]),
    );
    edit(
        &mut doc,
        update(vec![
            opcode(ProjectOpcodeEdit::Add {
                style: ProjectOpcodeStyle::Classic,
                after: None,
            }),
            opcode(ProjectOpcodeEdit::Edit {
                id: "effect-opcode@0".into(),
                name: Some("ScalePost".into()),
                inputs: Some("a".into()),
                out_types: Some("a".into()),
                code: Some("aValue xin\nxout aValue * 0.5".into()),
                comments: None,
            }),
            body("aout1 ScalePost ain1\naout2 ScalePost ain2"),
        ]),
    );
    assert_ne!(doc.effect_opcode_state(&target).unwrap().opcodes[0].id, id);
    assert_eq!(&doc.live_master_rack().unwrap(), fixed.initial());
    assert!(doc.live_mixer_candidate(&fixed).is_err());
    assert!(
        doc.live_mixer_routing_update(&routed)
            .unwrap()
            .retain_effect()
    );
}
