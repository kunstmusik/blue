use super::*;
use blue_data::project::{OpcodeDefinition, ProjectOpcodeEdit, ProjectOpcodeStyle};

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

fn audible(queue: &Queue, gain: f64) {
    let state = queue.lock();
    let processor = &state.audible_rack.as_ref().unwrap().processors[0];
    assert_eq!(processor.lanes.map(|lane| lane.gain), [gain; 2]);
}

#[test]
fn accepted_gain_body_and_history_report_only_the_audible_change() {
    for (index, dialog) in [(0, false), (1, true)] {
        let (mut doc, mut live, startup) = start();
        let queue = live.queue();
        queue.activate_mixer(&startup);
        if index == 1 {
            let kind = edit(&mut doc, MixerEdit::AddSubchannel {});
            assert!(!live.commit(&doc, kind));
            installed(&queue, &[]);
        }
        let channel = doc.mixer_snapshot().channels[index].id.clone();
        let kind = edit(
            &mut doc,
            MixerEdit::AddEffect {
                channel,
                tap: MixerTap::Pre,
                edits: vec![opcode(), calls("ScalePost")],
            },
        );
        assert!(!live.commit(&doc, kind));
        let key = doc.mixer_snapshot().channels[index].pre[0].id.clone();
        let id = doc.effect_opcode_state(&key).unwrap().opcodes[0].id.clone();
        let site = [(key.clone(), index * 4, 0)];
        installed(&queue, &site);
        audible(&queue, 0.5);

        let change = |value: &str| {
            let mut edits = vec![body(&id, None, value)];
            if dialog {
                edits.push(calls("ScalePost"));
            }
            MixerEdit::EditEffect {
                target: key.clone(),
                edits,
            }
        };
        let patch = doc.mixer_patch(change("0.25"));
        let mut step = doc.submit(ProjectOperation::Mixer(patch)).unwrap().unwrap();
        for (i, gain) in [0.25, 0.5, 0.25].into_iter().enumerate() {
            if i != 0 {
                step = doc.replay(&step.inverse).unwrap();
            }
            let kind = step.inverse.live_edit().unwrap();
            assert_eq!(kind, LiveEdit::MixerStructure);
            assert!(!live.commit(&doc, kind));
            installed(&queue, &site);
            audible(&queue, gain);
        }
        let kind = edit(&mut doc, change("0.5 + 0.1"));
        assert_eq!(kind, LiveEdit::MixerStructure);
        assert!(live.commit(&doc, kind));
        assert!(
            queue
                .take_notice()
                .unwrap()
                .contains("different Mixer compilation")
        );
        audible(&queue, 0.25);
        let kind = edit(
            &mut doc,
            MixerEdit::EditEffect {
                target: key.clone(),
                edits: vec![body(&id, None, "0.5"), calls("AnotherGain")],
            },
        );
        assert_eq!(kind, LiveEdit::Compiled);
        assert!(live.commit(&doc, kind));
        assert!(queue.take_notice().is_some());
        audible(&queue, 0.25);
    }
}

#[test]
fn undo_rename_republishes_the_confirmed_owner_even_when_its_lanes_are_identical() {
    let (mut doc, mut live, startup) = start();
    let queue = live.queue();
    queue.activate_mixer(&startup);
    let channel = doc.mixer_snapshot().channels[0].id.clone();
    let kind = edit(
        &mut doc,
        MixerEdit::AddEffect {
            channel,
            tap: MixerTap::Pre,
            edits: vec![opcode(), calls("ScalePost")],
        },
    );
    assert!(!live.commit(&doc, kind));
    let key = doc.mixer_snapshot().channels[0].pre[0].id.clone();
    let id = doc.effect_opcode_state(&key).unwrap().opcodes[0].id.clone();
    let site = [(key.clone(), 0, 0)];
    installed(&queue, &site);
    let update = |edits| MixerEdit::EditEffect {
        target: key.clone(),
        edits,
    };
    let rename = update(vec![
        calls("OtherGain"),
        body(&id, Some("OtherGain"), "0.5"),
    ]);
    let renamed = doc
        .submit(ProjectOperation::Mixer(doc.mixer_patch(rename)))
        .unwrap()
        .unwrap();
    let kind = renamed.inverse.live_edit().unwrap();
    assert_eq!(kind, LiveEdit::Compiled);
    live.commit(&doc, kind);
    let owners = queue.lock().gate_owners.clone().unwrap();
    queue
        .deliver_routing_with(pop(&queue), &Log::default(), |mut candidate, _| {
            assert!(candidate.resolve_dynamic(&owners, 256, 1024).is_err());
            Err(DeliveryError::Rejected("Unconfirmed private opcode".into()))
        })
        .unwrap();
    assert!(queue.take_notice().is_some());
    let adjust = || update(vec![body(&id, None, "0.25")]);
    let changed = doc
        .submit(ProjectOperation::Mixer(doc.mixer_patch(adjust())))
        .unwrap()
        .unwrap();
    let decline = |doc: &ProjectDocument, live: &mut Live, kind| {
        live.commit(doc, kind);
        queue
            .deliver_routing_with(pop(&queue), &Log::default(), |_, _| {
                panic!("replacement passed the refusal")
            })
            .unwrap();
        assert!(queue.take_notice().unwrap().contains("Restore"));
        audible(&queue, 0.5);
    };
    decline(&doc, &mut live, changed.inverse.live_edit().unwrap());
    let undo = doc.replay(&changed.inverse).unwrap();
    decline(&doc, &mut live, undo.inverse.live_edit().unwrap());
    let restored = doc.replay(&renamed.inverse).unwrap();
    live.commit(&doc, restored.inverse.live_edit().unwrap());
    // A compiled edit keeps its own notice, but restoring the exact
    // owner still needs a receipt to clear the previous refusal.
    let _ = queue.take_notice();
    installed(&queue, &site);
    assert!(queue.lock().cold_delivery_refusal.is_none());
    let kind = edit(&mut doc, adjust());
    assert!(!live.commit(&doc, kind));
    installed(&queue, &site);
    audible(&queue, 0.25);
}
