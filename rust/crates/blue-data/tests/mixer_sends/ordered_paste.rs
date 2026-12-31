use super::*;
use blue_data::project::{BsbKind, MixerEntryTransfer};
use serde_json::json;
use std::collections::HashSet;

fn fixture() -> ProjectDocument {
    let disabled = AUTOMATED.replace("<level>", "<enabled>false</enabled><level>");
    let input = with_source_send(&format!(
        "{disabled}<send><sendChannel>Master</sendChannel><level>0.1</level></send>"
    ))
    .replacen(
        r#"<soundLayer name="Layer 1">"#,
        r#"<soundLayer name="Layer 1"><parameterId>send-original</parameterId><parameterId>master-pre-gain</parameterId><parameterId>mixer-effect-0-parameter-0</parameterId><parameterId>mixer-send-0-parameter-0</parameterId>"#,
        1,
    );
    load(&input.replacen(
        "<name>Gain</name>\n          <enabled>true</enabled>",
        "<name>Gain</name>\n          <enabled>false</enabled>",
        1,
    ))
}

fn effect(doc: &ProjectDocument) -> MixerEntryTransfer {
    MixerEntryTransfer::Effect {
        effect: doc.copy_effect(&channel(doc, "Master").pre[0].id).unwrap(),
    }
}

fn send(doc: &ProjectDocument) -> MixerEntryTransfer {
    MixerEntryTransfer::Send {
        send: doc.copy_send(&channel(doc, "1").pre[0].id).unwrap(),
    }
}

fn paste(
    owner: &MixerChannel,
    after: Option<&MixerEntry>,
    entries: Vec<MixerEntryTransfer>,
) -> MixerEdit {
    MixerEdit::PasteChainEntries {
        channel: owner.id.clone(),
        tap: MixerTap::Pre,
        after: after.map(|entry| entry.id.clone()),
        entries,
    }
}

#[test]
fn one_paste_rekeys_each_member_and_undo_restores_the_exact_chain() {
    let mut doc = fixture();
    let source = channel(&doc, "1");
    let master = channel(&doc, "Master");
    let bus = channel(&doc, "Bus");
    let before = xml(&doc);
    let saved = doc.history_state();
    let edit = paste(
        &source,
        Some(&source.pre[0]),
        vec![effect(&doc), send(&doc), effect(&doc), send(&doc)],
    );
    assert_eq!(edit.label(), "Paste Mixer Entries");
    let change = apply(&mut doc, edit);
    assert_eq!(doc.revision(), 1);
    let pasted = doc.history_state();
    assert_ne!(pasted, saved);
    let chain = channel(&doc, "1").pre;
    let [anchor, first, send_a, second, send_b, tail] = chain.as_slice() else {
        panic!("unexpected pasted chain {chain:?}");
    };
    assert_eq!(anchor, &source.pre[0]);
    assert_eq!(tail, &source.pre[1]);
    assert_eq!(channel(&doc, "Master"), master);
    let mut keys = HashSet::new();
    for entry in chain.iter().chain(&master.pre) {
        assert!(keys.insert(&entry.id));
    }

    // Copies cannot capture a missing parameter that a Score lane still references.
    let mut parameters = HashSet::from([
        "mixer-effect-0-parameter-0".to_owned(),
        "mixer-send-0-parameter-0".to_owned(),
    ]);
    let mut controls = HashSet::new();
    let opcode_ids = |owner: &ProjectDocument| {
        [&master.pre[0], first, second].map(|entry| {
            owner.effect_opcode_state(&entry.id).unwrap().opcodes[0]
                .id
                .clone()
        })
    };
    let opcodes = opcode_ids(&doc);
    assert_eq!(opcodes.iter().collect::<HashSet<_>>().len(), 3);
    for entry in [&master.pre[0], first, second] {
        assert!(!entry.enabled);
        let snapshot = doc.effect_snapshot(&entry.id).unwrap();
        let knob = &snapshot.interface.widgets[1];
        let BsbKind::Knob { binding, .. } = &knob.kind else {
            panic!("expected the gain knob");
        };
        assert!(parameters.insert(binding.parameter_id.clone().unwrap()));
        assert!(controls.insert(knob.id.clone()));
    }
    assert!(parameters.insert("send-original".into()));
    assert!(anchor.send.as_ref().unwrap().amount_automated);
    for entry in [send_a, send_b] {
        assert!(!entry.enabled);
        let copied = entry.send.as_ref().unwrap();
        assert_eq!(copied.destination.as_ref(), Some(&bus.id));
        assert!(parameters.insert(copied.parameter_id.clone()));
        assert_eq!(copied.amount, 0.27);
        assert!(!copied.amount_automated);
        // Retained curve points still protect a manual copy from accidental deletion.
        reject(
            &mut doc,
            MixerEdit::RemoveEntry {
                target: entry.id.clone(),
            },
            EditError::MixerAutomationReference,
        );
    }

    let after = xml(&doc);
    let reopened = load(&after);
    assert_eq!(xml(&reopened), after);
    assert_eq!(doc.to_disk_csd().unwrap(), reopened.to_disk_csd().unwrap());
    let redo = doc.replay(&change.inverse).unwrap();
    assert!(redo.inverse.retained_bytes() > change.inverse.retained_bytes());
    assert_eq!(doc.history_state(), saved);
    assert_eq!(xml(&doc), before);
    assert_eq!(channel(&doc, "1"), source);
    doc.replay(&redo.inverse).unwrap();
    assert_eq!(doc.history_state(), pasted);
    assert_eq!(doc.revision(), 3);
    assert_eq!(xml(&doc), after);
    assert_eq!(channel(&doc, "1").pre, chain);
    assert_eq!(opcode_ids(&doc), opcodes);
}

#[test]
fn stale_anchor_and_bad_later_members_neither_consume_keys_nor_invalidate_redo() {
    let mut doc = fixture();
    let source = channel(&doc, "1");
    let bus = channel(&doc, "Bus");
    let valid = paste(&source, None, vec![effect(&doc), send(&doc)]);
    let stale = doc.mixer_patch(valid.clone());
    let change = apply(&mut doc, valid.clone());
    let committed = channel(&doc, "1");
    let redo = doc.replay(&change.inverse).unwrap();
    assert_eq!(
        doc.submit(ProjectOperation::Mixer(stale)).unwrap_err(),
        EditError::StaleRevision
    );
    let other = fixture();
    let master = channel(&doc, "Master");
    let cases = [
        (paste(&source, None, vec![]), EditError::EmptyMixerPaste),
        (
            paste(
                &source,
                Some(&committed.pre[2]),
                vec![effect(&doc), send(&doc)],
            ),
            EditError::MissingMixerEntryTarget,
        ),
        (
            paste(&bus, Some(&source.pre[0]), vec![effect(&doc), send(&doc)]),
            EditError::MixerEntryIndex,
        ),
        (
            paste(&master, Some(&master.post[0]), vec![effect(&doc)]),
            EditError::MixerEntryIndex,
        ),
        // Even a bypassed Send to the receiving Subchannel closes a feedback loop.
        (
            paste(&bus, None, vec![effect(&doc), send(&doc)]),
            EditError::MixerRouting(MixerRoutingIssue::Feedback),
        ),
        (
            paste(&source, None, vec![effect(&doc), send(&other)]),
            EditError::WrongDocument,
        ),
        (
            paste(&source, None, vec![send(&doc), effect(&other)]),
            EditError::WrongDocument,
        ),
    ];
    for (edit, expected) in cases {
        reject(&mut doc, edit, expected);
    }
    doc.replay(&redo.inverse).unwrap();
    assert_eq!(channel(&doc, "1"), committed);
    // A fresh load has an independent allocator. Clones share the original's counter.
    let mut control = fixture();
    let control_edit = paste(
        &channel(&control, "1"),
        None,
        vec![effect(&control), send(&control)],
    );
    let accepted = apply(&mut control, control_edit.clone());
    let forward = control.replay(&accepted.inverse).unwrap();
    control.replay(&forward.inverse).unwrap();
    apply(&mut control, control_edit);
    apply(&mut doc, valid);
    let ordinals = |owner: &ProjectDocument| {
        channel(owner, "1")
            .pre
            .iter()
            .map(|entry| entry.id.rsplit_once(':').unwrap().1.to_owned())
            .collect::<Vec<_>>()
    };
    assert_eq!(ordinals(&doc), ordinals(&control));
    assert_eq!(xml(&doc), xml(&control));
}

#[test]
fn replacing_the_undone_group_cannot_reuse_its_keys_or_replay_its_inverse() {
    let mut doc = fixture();
    let edit = paste(&channel(&doc, "1"), None, vec![effect(&doc), send(&doc)]);
    let old = apply(&mut doc, edit.clone());
    let old_state = doc.history_state();
    let old_chain = channel(&doc, "1").pre;
    let redo = doc.replay(&old.inverse).unwrap();
    apply(&mut doc, edit);
    let current = channel(&doc, "1").pre;
    assert_ne!(old_state, doc.history_state());
    for replacement in &current[2..] {
        assert!(old_chain.iter().all(|entry| entry.id != replacement.id));
    }
    assert_eq!(
        doc.replay(&redo.inverse).unwrap_err(),
        EditError::HistoryStateMismatch
    );
    assert_eq!(channel(&doc, "1").pre, current);
}

#[test]
fn only_named_project_transfers_cross_the_wire() {
    let doc = fixture();
    let edit = paste(&channel(&doc, "1"), None, vec![effect(&doc), send(&doc)]);
    let patch = serde_json::to_value(doc.mixer_patch(edit)).unwrap();
    assert_eq!(patch["op"]["type"], "pasteChainEntries");
    assert_eq!(patch["op"]["entries"][0]["type"], "effect");
    assert_eq!(patch["op"]["entries"][1]["type"], "send");
    let decoded: MixerPatch = serde_json::from_value(patch.clone()).unwrap();
    assert_eq!(serde_json::to_value(decoded).unwrap(), patch);
    for invalid in [
        json!(["send", patch["op"]["entries"][1]["send"]]),
        json!({"type": "restore", "key": 0}),
        json!({"type": "external", "path": "example.xml"}),
    ] {
        let mut altered = patch.clone();
        altered["op"]["entries"][1] = invalid;
        assert!(serde_json::from_value::<MixerPatch>(altered).is_err());
    }
    let mut malformed = patch.clone();
    malformed["op"]["entries"][1]["send"]["sendXml"] = json!("<effect/>");
    assert!(serde_json::from_value::<MixerPatch>(malformed).is_err());
    let mut altered = patch;
    altered["op"]["entries"][0]["grant"] = json!(true);
    assert!(serde_json::from_value::<MixerPatch>(altered).is_err());
}

#[test]
fn paste_checks_both_new_writers_and_the_order_of_existing_writers() {
    let mut doc = load(&wet_writes_to_bus());
    let wet = channel(&doc, "Wet");
    let bus = channel(&doc, "Bus");
    let master = channel(&doc, "Master");
    let writer = MixerEntryTransfer::Effect {
        effect: doc.copy_effect(&wet.pre[0].id).unwrap(),
    };
    for destination in [&bus, &master] {
        let edit = paste(destination, None, vec![writer.clone()]);
        reject(&mut doc, edit, EditError::MixerWriterReference);
    }
    // Bus sending to Wet would put Wet after the Bus it writes into.
    let reordered = paste(&bus, None, vec![send(&doc)]);
    reject(&mut doc, reordered, EditError::MixerWriterReference);

    // Reject the entire batch even if the leading Gain is safe on Bus.
    let mixed = paste(&bus, None, vec![effect(&doc), send(&doc)]);
    reject(&mut doc, mixed, EditError::MixerWriterReference);
    let safe = paste(&channel(&doc, "1"), None, vec![writer]);
    apply(&mut doc, safe);
}

#[test]
fn paste_cannot_retarget_an_instrument_call_to_a_different_gain() {
    let input = external_wrapper_call();
    // Also reject binding a formerly unresolved wrapper and retargeting a
    // bypassed gain that can become active while the project is running.
    for fixture in [
        input.clone(),
        input.replace("blueEffect0", "blueEffect2"),
        input.replacen(
            "<enabled>true</enabled>\n          <numIns>",
            "<enabled>false</enabled>\n          <numIns>",
            1,
        ),
    ] {
        let mut doc = load(&fixture);
        let master = channel(&doc, "Master");
        let post = MixerEntryTransfer::Effect {
            effect: doc.copy_effect(&master.post[0].id).unwrap(),
        };
        // Master Pre (0.25) supplies blueEffect0. An earlier Post copy (0.75)
        // would silently change the instrument even though both are named Gain.
        let edit = paste(&channel(&doc, "1"), None, vec![post]);
        reject(&mut doc, edit, EditError::ProjectOpcodeReferenced);
    }
}

#[test]
fn enabled_curve_and_renamed_send_survive_paste_but_replaced_destination_does_not() {
    let input = with_source_send("<send><sendChannel>Bus</sendChannel><level>0.5</level></send>")
        .replacen(
            r#"value="0.25" bdresolution="-1"/>"#,
            r#"value="0.25" bdresolution="-1" automationEnabled="true" curve="STEP"><line version="2" min="0" max="1"><linePoint x="0" y="0.25"/><linePoint x="1" y="0.75"/></line></parameter>"#,
            1,
        );
    let mut doc = load(&input);
    let source = channel(&doc, "1");
    let bus = channel(&doc, "Bus");
    let edit = paste(&source, None, vec![effect(&doc), send(&doc)]);
    apply(
        &mut doc,
        MixerEdit::RenameSubchannel {
            target: bus.id.clone(),
            name: "Hall".into(),
        },
    );
    let change = apply(&mut doc, edit.clone());
    let chain = channel(&doc, "1").pre;
    assert_eq!(chain[2].name, "Hall");
    assert_eq!(
        chain[2].send.as_ref().unwrap().destination.as_ref(),
        Some(&bus.id)
    );
    let copied = doc.copy_effect(&chain[1].id).unwrap().xml();
    assert!(copied.contains(r#"curve="STEP" automationEnabled="true""#));
    assert!(copied.contains(r#"<linePoint x="1.0" y="0.75"/>"#));
    assert!(!copied.contains("master-pre-gain"));
    reject(
        &mut doc,
        MixerEdit::RemoveEntry {
            target: chain[1].id.clone(),
        },
        EditError::MixerAutomationReference,
    );
    doc.replay(&change.inverse).unwrap();

    apply(&mut doc, MixerEdit::AddSubchannel {});
    let replacement = channel(&doc, "SubChannel2");
    apply(&mut doc, MixerEdit::RemoveSubchannel { target: bus.id });
    reject(&mut doc, edit.clone(), EditError::MissingMixerChannelTarget);
    apply(
        &mut doc,
        MixerEdit::RenameSubchannel {
            target: replacement.id,
            name: "Bus".into(),
        },
    );
    reject(&mut doc, edit, EditError::MissingMixerChannelTarget);
}

#[test]
fn send_copies_preserving_subchannel_order_need_no_external_writer_analysis() {
    let input = with_source_send(AUTOMATED).replace(
        "<arrangement>",
        r#"<globalOrcSco><globalOrc>#include "unresolved.orc"</globalOrc></globalOrcSco><arrangement>"#,
    );
    let mut doc = load(&input);
    let source = channel(&doc, "1");
    let edit = paste(&source, None, vec![send(&doc), send(&doc)]);
    apply(&mut doc, edit);
    assert_eq!(channel(&doc, "1").pre.len(), source.pre.len() + 2);
}

#[test]
fn a_new_wrapper_does_not_rebind_existing_slots_in_a_scripted_project() {
    let mut doc = load(&STUDY.replace("GenericInstrument", "PythonInstrument"));
    let master = channel(&doc, "Master");
    let post = MixerEdit::PasteChainEntries {
        channel: master.id.clone(),
        tap: MixerTap::Post,
        after: None,
        entries: vec![effect(&doc)],
    };
    apply(&mut doc, post);
    assert_eq!(channel(&doc, "Master").post.len(), master.post.len() + 1);
}
