use super::*;
use crate::project::{EffectTransfer, OpcodeDefinition, ProjectOpcodeEdit, ProjectPropertiesEdit};

const FILTER: &str =
    include_str!("../../../../../../../../../../fixtures/live-private-filter.blue");

fn master_effect(doc: &ProjectDocument) -> String {
    doc.mixer_snapshot().channels.last().unwrap().post[0]
        .id
        .clone()
}

fn paste(doc: &mut ProjectDocument, effect: EffectTransfer) -> ProjectChange {
    let channel = doc
        .mixer_channel_id_at(MixerChannelKind::Master, None)
        .unwrap();
    edit(
        doc,
        MixerEdit::PasteEffect {
            channel,
            tap: MixerTap::Post,
            after: None,
            effect,
        },
    )
}

fn empty() -> (ProjectDocument, EffectTransfer) {
    let mut doc = load(FILTER);
    let target = master_effect(&doc);
    let copy = doc.copy_effect(&target).unwrap();
    edit(&mut doc, MixerEdit::RemoveEntry { target });
    (doc, copy)
}

#[test]
fn a_filter_uses_private_memory_and_requires_a_removal_receipt_before_substitution() {
    let (mut doc, filter) = empty();
    let pass = prepare(&doc);
    let initial = pass.dynamic_owners().unwrap();
    let pasted = paste(&mut doc, filter.clone());
    let mut candidate = doc.live_mixer_routing_update(&pass).unwrap();
    assert!(candidate.cold_private_gain_owner().is_none());
    assert!(candidate.cold_manual_gains().is_empty());
    let processor = &candidate.effect().processors[0];
    assert!(processor.stateful.is_some());
    assert!(processor.binding.is_none());
    let (name, body) = processor.cold_definition().unwrap();
    assert_eq!(name, "blueRustMixerFilter");
    assert_eq!(
        body,
        ";@blue-live-mixer-instr-v1\n;@blue-live-mixer-body\ngaBlueMixerColdOut1 butterlp gaBlueMixerColdIn1, 800\ngaBlueMixerColdOut2 = gaBlueMixerColdIn2\n"
    );
    let installed = candidate.resolve_dynamic(&initial, 256, 1024).unwrap();
    assert!(!installed.same_private_gain_site(&installed));
    let target = master_effect(&doc);
    let bypass = edit(
        &mut doc,
        MixerEdit::SetEntryEnabled {
            target: target.clone(),
            enabled: false,
        },
    );
    let (_, disabled) = resolve(&doc, &pass, &installed);
    assert!(!disabled.same_private_gain_site(&installed));
    doc.replay(&bypass.inverse).unwrap();
    resolve(&doc, &pass, &disabled);

    let opcode = doc.effect_opcode_state(&target).unwrap().opcodes.remove(0);
    let original = OpcodeDefinition::from(&opcode);
    let update = |doc: &mut ProjectDocument, edits| {
        edit(
            doc,
            MixerEdit::EditEffect {
                target: target.clone(),
                edits,
            },
        )
    };
    let calls = |cutoff| EffectEdit::Definition {
        name: "Post filter".into(),
        inputs: 2,
        outputs: 2,
        modern: false,
        code: format!("aout1 BlueLibraryFixtureFilter ain1, {cutoff}\naout2 = ain2"),
        comments: String::new(),
    };
    let rejected = |doc: &ProjectDocument| {
        let mut next = doc.live_mixer_routing_update(&pass).unwrap();
        assert!(!installed.matches_cold_inserts(&next));
        assert_ne!(candidate.effect(), next.effect());
        assert!(next.resolve_dynamic(&installed, 256, 1024).is_err());
    };
    let changed = update(&mut doc, vec![calls(801)]);
    let mut next = doc.live_mixer_routing_update(&pass).unwrap();
    let audible = candidate.effect();
    assert!(!audible.processors[0].matches_owner(&next.effect().processors[0]));
    assert!(!next.effect().preserves_stateful_owners(audible));
    assert!(
        next.clone()
            .retain_unavailable_effects(audible.processors.iter())
    );
    assert!(
        next.clone()
            .retain_unavailable_effects_against(audible.processors.iter(), Some(&initial))
    );
    assert!(
        next.clone()
            .retain_unavailable_effects_against(audible.processors.iter(), Some(&disabled))
    );
    assert!(next.clone().resolve_dynamic(&disabled, 256, 1024).is_err());
    assert!(!next.retain_unavailable_effects_against(audible.processors.iter(), Some(&installed)));
    let mut stale = next.clone();
    let replaced = next.resolve_dynamic(&installed, 256, 1024).unwrap();
    assert!(installed.confirms_filter_change(&replaced, audible.processors.iter(), next.effect()));
    assert!(!installed.confirms_filter_change(
        &replaced,
        next.effect().processors.iter(),
        next.effect()
    ));
    let undo = doc.replay(&changed.inverse).unwrap();
    let (_, reverted) = resolve(&doc, &pass, &replaced);
    assert!(replaced.confirms_filter_change(&reverted, next.effect().processors.iter(), audible));
    assert!(stale.resolve_dynamic(&reverted, 256, 1024).is_err());
    let redo = doc.replay(&undo.inverse).unwrap();
    let (_, redone) = resolve(&doc, &pass, &reverted);
    assert!(reverted.confirms_filter_change(&redone, audible.processors.iter(), next.effect()));
    doc.replay(&redo.inverse).unwrap();

    let removed = update(
        &mut doc,
        vec![
            definition(GAIN),
            EffectEdit::Opcode {
                edit: ProjectOpcodeEdit::Remove {
                    id: opcode.id.clone(),
                },
            },
        ],
    );
    rejected(&doc);
    let replaced = update(
        &mut doc,
        vec![
            EffectEdit::Opcode {
                edit: ProjectOpcodeEdit::Insert {
                    after: None,
                    definitions: vec![original],
                },
            },
            calls(800),
        ],
    );
    assert_ne!(
        doc.effect_opcode_state(&target).unwrap().opcodes[0].id,
        opcode.id
    );
    rejected(&doc);
    doc.replay(&replaced.inverse).unwrap();
    doc.replay(&removed.inverse).unwrap();

    let undo = doc.replay(&pasted.inverse).unwrap();
    let (_, retired) = resolve(&doc, &pass, &installed);
    doc.replay(&undo.inverse).unwrap();
    let (_, restored) = resolve(&doc, &pass, &retired);
    assert_eq!(restored.cold_placements(), installed.cold_placements());
    edit(
        &mut doc,
        MixerEdit::RemoveEntry {
            target: target.clone(),
        },
    );
    paste(&mut doc, filter);
    assert_ne!(master_effect(&doc), target);
    rejected(&doc);
}

#[test]
fn an_independent_mute_receipt_cannot_also_authorize_a_cutoff_change() {
    let (mut doc, filter) = empty();
    let pass = prepare(&doc);
    paste(&mut doc, filter);
    let (_, installed) = resolve(&doc, &pass, &pass.dynamic_owners().unwrap());
    let target = master_effect(&doc);
    edit(
        &mut doc,
        MixerEdit::EditEffect {
            target,
            edits: vec![EffectEdit::Definition {
                name: "Post filter".into(),
                inputs: 2,
                outputs: 2,
                modern: false,
                code: "aout1 BlueLibraryFixtureFilter ain1, 801\naout2 = ain2".into(),
                comments: String::new(),
            }],
        },
    );
    let source = doc.mixer_snapshot().channels[0].id.clone();
    edit(
        &mut doc,
        MixerEdit::SetChannelGates {
            target: source,
            muted: Some(true),
            solo: None,
        },
    );
    let mut gates = doc.live_mixer_routing_gates(&pass).unwrap();
    let muted = gates.resolve_dynamic(&installed, 256, 1024).unwrap();
    assert_eq!(gates.graph().strips[0].gate, 0.);
    let mut proposal = doc.live_mixer_routing_update(&pass).unwrap();
    assert!(
        proposal
            .clone()
            .resolve_dynamic(&installed, 256, 1024)
            .is_ok()
    );
    assert!(proposal.resolve_dynamic(&muted, 256, 1024).is_err());
}

#[test]
fn a_filter_requires_the_exact_stereo_calls_body_and_bounded_cutoff() {
    for (from, bad) in [
        ("800", "0"),
        ("800", "-1"),
        ("800", "22050"),
        ("800", "22051"),
        ("800", "8e2"),
        ("800", "0800"),
        ("800", "800."),
        ("800", "800.1.1"),
        ("800", "NaN"),
        ("800", "$cutoff"),
        ("800", "800 + 1"),
        ("800", "800\naout1 = ain2"),
        ("ain1, 800", "ain2, 800"),
        ("aout2 = ain2", "aout2 = ain1"),
        ("xout aWet", "xout aWet * 0.5"),
        ("aWet butterlp", "aWet butterhp"),
        ("aInput, kCutoff xin", "setksmps 1\naInput, kCutoff xin"),
        ("BlueLibraryFixtureFilter", "Other_blueMixerColdName"),
    ] {
        let mut doc = load(&FILTER.replace(from, bad));
        let target = master_effect(&doc);
        let removal = edit(&mut doc, MixerEdit::RemoveEntry { target });
        let pass = prepare(&doc);
        doc.replay(&removal.inverse).unwrap();
        assert!(doc.live_mixer_routing_update(&pass).is_err(), "{bad}");
    }
    let mut doc = load(&FILTER.replace("800", "799.5"));
    let target = master_effect(&doc);
    let removal = edit(&mut doc, MixerEdit::RemoveEntry { target });
    let pass = prepare(&doc);
    doc.replay(&removal.inverse).unwrap();
    let next = doc.live_mixer_routing_update(&pass).unwrap();
    assert!(
        next.effect().processors[0]
            .cold_definition()
            .unwrap()
            .1
            .contains(", 799.5\n")
    );
}

#[test]
fn multiple_opcodes_are_unsupported_even_when_both_have_valid_keys() {
    let mut doc = load(&FILTER.replace(
        "</opcodeList>",
        r#"<udo><opcodeName>AlsoLocal</opcodeName><outTypes>a</outTypes><inTypes>a</inTypes>
        <codeBody>aValue xin
xout aValue</codeBody></udo></opcodeList>"#,
    ));
    let target = master_effect(&doc);
    let removed = edit(
        &mut doc,
        MixerEdit::RemoveEntry {
            target: target.clone(),
        },
    );
    let pass = prepare(&doc);
    doc.replay(&removed.inverse).unwrap();
    assert_eq!(doc.effect_opcode_state(&target).unwrap().opcodes.len(), 2);
    let error = doc
        .live_mixer_routing_update(&pass)
        .expect_err("refuse multiple UDOs");
    assert!(error.to_string().contains("an isolated UDO"), "{error}");
}

#[test]
fn filter_requires_an_empty_startup_and_the_original_layout() {
    let saved = load(FILTER);
    assert!(
        saved
            .prepare_cold_mixer_routing(&saved.to_realtime_engine_plan().unwrap())
            .is_err()
    );
    let (mut doc, filter) = empty();
    let pass = prepare(&doc);
    let master = doc
        .mixer_channel_id_at(MixerChannelKind::Master, None)
        .unwrap();
    insert(&mut doc, &master, MixerTap::Post, GAIN);
    let target = master_effect(&doc);
    edit(
        &mut doc,
        MixerEdit::SetEntryEnabled {
            target: target.clone(),
            enabled: false,
        },
    );
    let occupied = prepare(&doc);
    edit(&mut doc, MixerEdit::RemoveEntry { target });
    paste(&mut doc, filter);
    assert!(doc.live_mixer_routing_update(&occupied).is_err());
    assert!(doc.live_mixer_routing_update(&pass).is_ok());
    for change in [
        ProjectPropertiesEdit {
            sample_rate: Some("48000".into()),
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
        assert!(doc.live_mixer_routing_update(&pass).is_err());
        doc.replay(&edit.inverse).unwrap();
    }
    let target = master_effect(&doc);
    let duplicate = edit(
        &mut doc,
        MixerEdit::DuplicateEffect {
            target: target.clone(),
        },
    );
    assert!(doc.live_mixer_routing_update(&pass).is_err());
    doc.replay(&duplicate.inverse).unwrap();
    edit(
        &mut doc,
        MixerEdit::MoveEntry {
            target,
            tap: MixerTap::Pre,
            index: 0,
        },
    );
    assert!(doc.live_mixer_routing_update(&pass).is_err());
}

fn scaled_filter(name: &str, value: &str) -> String {
    FILTER
        .replace("BlueLibraryFixtureFilter", name)
        .replace("800", "1500")
        .replace("xout aWet", &format!("xout aWet * ${name}"))
        .replace("aout2 = ain2", &format!("aout2 = ain2 * ${name}"))
        .replace("<arrangement>", &format!("<globalOrcSco><globalOrc>#define {name} #{value}#</globalOrc></globalOrcSco><arrangement>"))
}

#[test]
fn the_private_opcode_and_numeric_macro_share_spelling_but_not_execution() {
    for (name, gain) in [("BlueLibraryFixtureFilter", "0.5"), ("LocalCut", "0.25")] {
        let mut doc = load(&scaled_filter(name, gain));
        let target = master_effect(&doc);
        let copy = doc.copy_effect(&target).unwrap();
        let opcode = doc.effect_opcode_state(&target).unwrap().opcodes[0]
            .id
            .clone();
        let removed = edit(
            &mut doc,
            MixerEdit::RemoveEntry {
                target: target.clone(),
            },
        );
        let pass = prepare(&doc);
        assert!(pass.csd_text.contains(&format!("#define {name} #{gain}#")));
        let initial = pass.dynamic_owners().unwrap();
        doc.replay(&removed.inverse).unwrap();
        let mut candidate = doc.live_mixer_routing_update(&pass).unwrap();
        let processor = &candidate.effect().processors[0];
        let (symbol, body) = processor.cold_definition().unwrap();
        assert_eq!(symbol, "blueRustMixerFilter");
        assert_eq!(
            body,
            format!(
                ";@blue-live-mixer-instr-v1\n;@blue-live-mixer-body\naWet butterlp gaBlueMixerColdIn1, 1500\ngaBlueMixerColdOut1 = aWet * {gain}\ngaBlueMixerColdOut2 = gaBlueMixerColdIn2 * {gain}\n"
            )
        );
        let mut stale = candidate.clone();
        let installed = candidate.resolve_dynamic(&initial, 256, 1024).unwrap();
        let bypass = edit(
            &mut doc,
            MixerEdit::SetEntryEnabled {
                target: target.clone(),
                enabled: false,
            },
        );
        let (_, disabled) = resolve(&doc, &pass, &installed);
        doc.replay(&bypass.inverse).unwrap();
        let (_, enabled) = resolve(&doc, &pass, &disabled);
        let retired = edit(
            &mut doc,
            MixerEdit::RemoveEntry {
                target: target.clone(),
            },
        );
        let (_, empty) = resolve(&doc, &pass, &enabled);
        assert!(stale.resolve_dynamic(&empty, 256, 1024).is_err());
        doc.replay(&retired.inverse).unwrap();
        let (_, restored) = resolve(&doc, &pass, &empty);
        assert_eq!(installed.cold_placements(), restored.cold_placements());
        assert_eq!(
            doc.effect_opcode_state(&target).unwrap().opcodes[0].id,
            opcode
        );
        let changed = edit(
            &mut doc,
            MixerEdit::EditEffect {
                target: target.clone(),
                edits: vec![EffectEdit::Definition {
                    name: "Scaled filter".into(),
                    inputs: 2,
                    outputs: 2,
                    modern: false,
                    code: format!("aout1 {name} ain1, 250\naout2 = ain2 * ${name}"),
                    comments: String::new(),
                }],
            },
        );
        let mut scaled = doc.live_mixer_routing_update(&pass).unwrap();
        assert!(scaled.resolve_dynamic(&restored, 256, 1024).is_err());
        doc.replay(&changed.inverse).unwrap();
        let duplicate = edit(
            &mut doc,
            MixerEdit::DuplicateEffect {
                target: target.clone(),
            },
        );
        assert!(doc.live_mixer_routing_update(&pass).is_err());
        doc.replay(&duplicate.inverse).unwrap();
        edit(
            &mut doc,
            MixerEdit::RemoveEntry {
                target: target.clone(),
            },
        );
        paste(&mut doc, copy);
        assert_ne!(master_effect(&doc), target);
        let mut replacement = doc.live_mixer_routing_update(&pass).unwrap();
        assert!(replacement.resolve_dynamic(&restored, 256, 1024).is_err());
    }
}

#[test]
fn both_macro_uses_and_the_private_call_must_match_the_running_source() {
    // Substrings of generated names and the stock namespace are rejected
    // before a pass can claim an independent numeric source.
    for name in ["Mixer", "M_Custom"] {
        let mut doc = load(&scaled_filter(name, "0.5"));
        let target = master_effect(&doc);
        edit(&mut doc, MixerEdit::RemoveEntry { target });
        let plan = doc.to_realtime_engine_plan().unwrap();
        assert!(doc.prepare_cold_mixer_routing(&plan).is_err(), "{name}");
    }
    let xml = scaled_filter("LocalCut", "0.5");
    for (original, changed) in [
        ("#define LocalCut", "#define AnotherCut"),
        ("#define LocalCut #0.5#", ""),
        ("#define LocalCut #0.5#", "#define M_PI #0.5#"),
        ("xout aWet * $LocalCut", "xout aWet"),
        ("xout aWet * $LocalCut", "xout aWet * $LocalCut * 2"),
        ("aout2 = ain2 * $LocalCut", "aout2 = ain2"),
        ("ain2 * $LocalCut", "ain2 * $LocalCutExtra"),
        ("ain2 * $LocalCut", "ain2 * $M_PI"),
        ("aout1 LocalCut", "aout1 $LocalCut"),
        ("aout1 LocalCut", "aout1 AnotherCut"),
    ] {
        let mut doc = load(&xml.replace(original, changed));
        let target = master_effect(&doc);
        let removal = edit(&mut doc, MixerEdit::RemoveEntry { target });
        let pass = prepare(&doc);
        doc.replay(&removal.inverse).unwrap();
        assert!(doc.live_mixer_routing_update(&pass).is_err(), "{changed}");
    }
}

#[test]
fn a_stale_filter_source_allows_safety_mute_but_cannot_reopen_or_move() {
    let mut doc = load(&scaled_filter("LocalCut", "0.5"));
    let target = master_effect(&doc);
    let removal = edit(
        &mut doc,
        MixerEdit::RemoveEntry {
            target: target.clone(),
        },
    );
    let pass = prepare(&doc);
    doc.replay(&removal.inverse).unwrap();
    let (_, installed) = resolve(&doc, &pass, &pass.dynamic_owners().unwrap());
    let moved = edit(
        &mut doc,
        MixerEdit::MoveEntry {
            target,
            tap: MixerTap::Pre,
            index: 0,
        },
    );
    assert!(doc.live_mixer_routing_update(&pass).is_err());
    doc.replay(&moved.inverse).unwrap();

    let patch = doc.project_code_patch(
        crate::project::ProjectCodeField::GlobalOrchestra,
        "#define LocalCut #0.50#".into(),
    );
    let changed = doc
        .submit(ProjectOperation::ProjectCode(patch))
        .unwrap()
        .unwrap();
    assert!(doc.live_mixer_routing_update(&pass).is_err());
    let source = doc.mixer_snapshot().channels[0].id.clone();
    let mute = edit(
        &mut doc,
        MixerEdit::SetChannelGates {
            target: source,
            muted: Some(true),
            solo: None,
        },
    );
    let mut gates = doc.live_mixer_routing_gates(&pass).unwrap();
    let closed = gates.resolve_dynamic(&installed, 256, 1024).unwrap();
    assert_eq!(gates.graph().strips[0].gate, 0.);
    doc.replay(&mute.inverse).unwrap();
    assert!(
        doc.live_mixer_routing_gates(&pass)
            .unwrap()
            .resolve_dynamic(&closed, 256, 1024)
            .is_err()
    );
    doc.replay(&changed.inverse).unwrap();
    let mut open = doc.live_mixer_routing_gates(&pass).unwrap();
    open.resolve_dynamic(&closed, 256, 1024).unwrap();
    assert_eq!(open.graph().strips[0].gate, 1.);
}
