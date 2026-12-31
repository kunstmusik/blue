use super::*;
use crate::project::{OpcodeDefinition, ProjectOpcodeEdit, ProjectOpcodeStyle};

fn calls(name: &str) -> EffectEdit {
    EffectEdit::Definition {
        name: "Gain".into(),
        inputs: 2,
        outputs: 2,
        modern: false,
        code: format!("aout1 {name} ain1\naout2 {name} ain2"),
        comments: String::new(),
    }
}

fn opcode() -> EffectEdit {
    EffectEdit::Opcode {
        edit: ProjectOpcodeEdit::Insert {
            after: None,
            definitions: vec![OpcodeDefinition {
                name: "ScalePost".into(),
                style: ProjectOpcodeStyle::Classic,
                inputs: "a".into(),
                out_types: "a".into(),
                code: "aValue xin\nxout aValue * 0.5".into(),
                comments: String::new(),
            }],
        },
    }
}

fn add(doc: &mut ProjectDocument) -> (String, String) {
    let channel = doc.mixer_snapshot().channels[0].id.clone();
    edit(
        doc,
        MixerEdit::AddEffect {
            channel,
            tap: MixerTap::Post,
            edits: vec![opcode(), calls("ScalePost")],
        },
    );
    let key = doc.mixer_snapshot().channels[0].post[1].id.clone();
    let id = doc.effect_opcode_state(&key).unwrap().opcodes[0].id.clone();
    (key, id)
}

fn body(id: &str, name: Option<&str>, value: &str) -> EffectEdit {
    EffectEdit::Opcode {
        edit: ProjectOpcodeEdit::Edit {
            id: id.into(),
            name: name.map(String::from),
            inputs: None,
            out_types: None,
            code: Some(format!("aValue xin\nxout aValue * {value}")),
            comments: None,
        },
    }
}

#[test]
fn private_gain_follows_the_entry_and_lowers_only_the_confirmed_site() {
    let mut doc = load(STUDY);
    let pass = prepare(&doc);
    let ordinary = startup(&doc);
    let initial = pass.dynamic_owners().unwrap();
    let (key, id) = add(&mut doc);
    assert!(doc.live_mixer_routing_update(&ordinary).is_err());
    let disable = edit(
        &mut doc,
        MixerEdit::SetEntryEnabled {
            target: key.clone(),
            enabled: false,
        },
    );
    let (_, disabled) = resolve(&doc, &pass, &initial);
    assert_eq!(disabled.cold_placements(), [(key.clone(), 1, 1)]);
    doc.replay(&disable.inverse).unwrap();
    let (_, mut owners) = resolve(&doc, &pass, &disabled);
    assert!(disabled.same_private_gain_site(&owners));

    let [source, room, _, master] = doc.mixer_snapshot().channels.try_into().unwrap();
    for (channel, tap, site) in [
        (source.id, MixerTap::Pre, 0),
        (room.id.clone(), MixerTap::Pre, 2),
        (room.id, MixerTap::Post, 3),
        (master.id.clone(), MixerTap::Pre, 6),
        (master.id, MixerTap::Post, 7),
    ] {
        edit(
            &mut doc,
            MixerEdit::MoveEntryTo {
                target: key.clone(),
                channel,
                tap,
                index: 0,
            },
        );
        let (_, moved) = resolve(&doc, &pass, &owners);
        assert_eq!(moved.cold_placements(), [(key.clone(), site, 0)]);
        assert!(!owners.same_private_gain_site(&moved));
        let change = edit(
            &mut doc,
            MixerEdit::EditEffect {
                target: key.clone(),
                edits: vec![body(&id, None, "0.25")],
            },
        );
        let mut candidate = doc.live_mixer_routing_update(&pass).unwrap();
        assert!(candidate.resolve_dynamic(&owners, 256, 1024).is_err());
        let (_, updated) = resolve(&doc, &pass, &moved);
        assert!(moved.same_private_gain_site(&updated));
        let processor = &candidate.effect().processors[0];
        assert_eq!(processor.lanes.map(|lane| lane.gain), [0.25; 2]);
        let (_, code) = processor.cold_definition().unwrap();
        assert!(!code.contains("ScalePost") && !code.contains("aValue"));
        doc.replay(&change.inverse).unwrap();
        (_, owners) = resolve(&doc, &pass, &updated);
    }
    let removal = edit(
        &mut doc,
        MixerEdit::RemoveEntry {
            target: key.clone(),
        },
    );
    let (_, retired) = resolve(&doc, &pass, &owners);
    doc.replay(&removal.inverse).unwrap();
    let (_, restored) = resolve(&doc, &pass, &retired);
    assert_eq!(doc.effect_opcode_state(&key).unwrap().opcodes[0].id, id);
    assert_eq!(restored.cold_placements(), owners.cold_placements());
}

#[test]
fn private_gain_rejects_rebinding_a_second_insert_or_an_unqualified_body() {
    let mut doc = load(STUDY);
    let pass = prepare(&doc);
    let (key, id) = add(&mut doc);
    let (_, owners) = resolve(&doc, &pass, &pass.dynamic_owners().unwrap());
    let apply = |doc: &mut ProjectDocument, edits| {
        edit(
            doc,
            MixerEdit::EditEffect {
                target: key.clone(),
                edits,
            },
        )
    };
    let rejected = |doc: &ProjectDocument| {
        let mut candidate = doc.live_mixer_routing_update(&pass).unwrap();
        assert!(!owners.matches_cold_inserts(&candidate));
        assert!(candidate.resolve_dynamic(&owners, 256, 1024).is_err());
    };
    let renamed = apply(
        &mut doc,
        vec![calls("OtherGain"), body(&id, Some("OtherGain"), "0.5")],
    );
    rejected(&doc);
    doc.replay(&renamed.inverse).unwrap();

    // Remove the callers before the UDO, then reintroduce exactly the
    // previous definition without publishing the intermediate document.
    let removed = apply(
        &mut doc,
        vec![
            definition(GAIN),
            EffectEdit::Opcode {
                edit: ProjectOpcodeEdit::Remove { id: id.clone() },
            },
        ],
    );
    rejected(&doc);
    let rekeyed = apply(&mut doc, vec![opcode(), calls("ScalePost")]);
    assert_ne!(doc.effect_opcode_state(&key).unwrap().opcodes[0].id, id);
    rejected(&doc);
    doc.replay(&rekeyed.inverse).unwrap();
    doc.replay(&removed.inverse).unwrap();
    let malformed = edit(
        &mut doc,
        MixerEdit::EditEffect {
            target: key.clone(),
            edits: vec![body(&id, None, "0.5 + 0.1")],
        },
    );
    assert!(doc.live_mixer_routing_update(&pass).is_err());
    doc.replay(&malformed.inverse).unwrap();
    let room = bus(&doc, 0);
    insert(&mut doc, &room, MixerTap::Pre, GAIN);
    assert!(doc.live_mixer_routing_update(&pass).is_err());
}

fn probe_writer(doc: &mut ProjectDocument, probe: &str) -> ProjectChange {
    let owner = doc.instrument_targets().remove(0);
    let patch = doc.patch(
        None,
        ProjectEdit {
            instrument: Some(InstrumentEdit {
                target: owner.id,
                text: format!("{probe}\n{}", owner.text.unwrap()),
                ..Default::default()
            }),
            ..Default::default()
        },
    );
    doc.submit(ProjectOperation::Text(patch)).unwrap().unwrap()
}

#[test]
fn private_gain_ports_are_reserved_in_the_running_and_edited_orchestras() {
    for (probe, computed) in [
        ("kProbe chnget \"gk_BlueMixerRack0_0\"", false),
        ("gk_BlueMixerRack15_0 = 0.125", false),
        ("kProbe chnget \"gk_blueRustMixerGain_1023\"", false),
        ("gk_blueRustMixerGain_0 = 0.25", false),
        (
            "Sname strcat \"gk_Blue\", \"MixerRack0_0\"\nkProbe chnget Sname",
            true,
        ),
        (
            "Sname strcat \"gk_blueRust\", \"MixerGain_0\"\nchnset 0.25, Sname",
            true,
        ),
    ] {
        let mut doc = load(STUDY);
        let collision = probe_writer(&mut doc, probe);
        let plan = doc.to_realtime_engine_plan().unwrap();
        let original = doc.prepare_cold_mixer_routing(&plan);
        let pass = if computed {
            let cold = original.unwrap();
            assert!(cold.dynamic_owners().unwrap().supports_cold_placements());
            cold
        } else {
            assert!(original.is_err());
            let ordinary = doc.prepare_dynamic_mixer_routing(&plan).unwrap();
            assert!(
                !ordinary
                    .dynamic_owners()
                    .unwrap()
                    .supports_cold_placements()
            );
            ordinary
        };

        // Removing the reference in the editor can't change the running CSD.
        doc.replay(&collision.inverse).unwrap();
        let clean = prepare(&doc);
        add(&mut doc);
        assert!(doc.live_mixer_routing_update(&pass).is_err());
        assert!(doc.live_mixer_routing_update(&clean).is_ok());

        let conflict = probe_writer(&mut doc, probe);
        assert!(doc.live_mixer_routing_update(&clean).is_err());
        doc.replay(&conflict.inverse).unwrap();
        assert!(doc.live_mixer_routing_update(&clean).is_ok());
    }
}
