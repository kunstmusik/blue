use super::*;
use crate::project::{EditError, EffectEdit, MixerTap, ProjectOperation, UndoRecord};

fn edit(doc: &mut ProjectDocument, action: MixerEdit) -> UndoRecord {
    doc.submit(ProjectOperation::Mixer(doc.mixer_patch(action)))
        .unwrap()
        .unwrap()
        .inverse
}

fn study() -> ProjectDocument {
    let mut doc = ProjectDocument::default();
    let xml = include_str!("../../../../../../fixtures/live-terminal-return.blue").replace(
        "<outChannel>Room</outChannel>",
        "<outChannel>Master</outChannel>",
    );
    assert!(doc.load_xml(&xml, "order.blue", "order").ok);
    let [source, room, _] = doc.mixer_snapshot().channels.try_into().unwrap();
    for (channel, tap) in [(source.id, MixerTap::Post), (room.id, MixerTap::Pre)] {
        edit(
            &mut doc,
            MixerEdit::AddEffect {
                channel,
                tap,
                edits: vec![EffectEdit::Definition {
                    name: "Trim".into(),
                    inputs: 2,
                    outputs: 2,
                    modern: true,
                    code: "aout1 = ain1 * 0.5\naout2 = ain2 * 0.25".into(),
                    comments: String::new(),
                }],
            },
        );
    }
    let target = doc.mixer_snapshot().channels[0].post[1].id.clone();
    edit(
        &mut doc,
        MixerEdit::MoveEntry {
            target,
            tap: MixerTap::Post,
            index: 0,
        },
    );
    doc
}

fn insert(doc: &mut ProjectDocument) -> (PendingMixerDependency, String, UndoRecord) {
    insert_middle(doc, false)
}

fn insert_middle(
    doc: &mut ProjectDocument,
    before: bool,
) -> (PendingMixerDependency, String, UndoRecord) {
    let source = &doc.mixer_snapshot().channels[0];
    let mut copy = doc.clone();
    edit(
        &mut copy,
        MixerEdit::AddEffect {
            channel: source.id.clone(),
            tap: MixerTap::Pre,
            edits: vec![],
        },
    );
    let effect = copy
        .copy_effect(&copy.mixer_snapshot().channels[0].pre[0].id)
        .unwrap();
    let prior = doc.publication();
    let base = doc.revision();
    let action = if before {
        MixerEdit::PasteEffectBefore {
            channel: source.id.clone(),
            tap: MixerTap::Post,
            before: source.post[1].id.clone(),
            effect,
        }
    } else {
        MixerEdit::PasteEffect {
            channel: source.id.clone(),
            tap: MixerTap::Post,
            after: Some(source.post[0].id.clone()),
            effect,
        }
    };
    let undo = edit(doc, action);
    assert!(PendingMixerDependency::start(doc, &prior, base - 1).is_none());
    assert!(PendingMixerDependency::start(doc, &Publication::default(), base).is_none());
    let pending = PendingMixerDependency::start(doc, &prior, base).unwrap();
    (
        pending,
        doc.mixer_snapshot().channels[0].post[1].id.clone(),
        undo,
    )
}

#[test]
fn only_the_pasted_effect_can_claim_the_adjacent_publication() {
    for before in [false, true] {
        let mut doc = study();
        let previous = doc.publication();
        let revision = doc.revision();
        let other = doc.mixer_snapshot().channels[0].post[0].id.clone();
        let (_, owner, undo) = insert_middle(&mut doc, before);
        assert!(doc.pasted_mixer_effect(&previous, revision, &owner));
        assert!(!doc.pasted_mixer_effect(&previous, revision, &other));
        assert!(!doc.pasted_mixer_effect(&previous, revision - 1, &owner));
        assert!(!doc.pasted_mixer_effect(&study().publication(), revision, &owner));
        let redo = doc.replay(&undo).unwrap().inverse;
        let undone = doc.publication();
        let prior = doc.revision();
        doc.replay(&redo).unwrap();
        assert!(!doc.pasted_mixer_effect(&undone, prior, &owner));
        assert!(!doc.pasted_mixer_effect(&previous, revision, &owner));
    }
}

fn movement(doc: &mut ProjectDocument, index: usize) -> UndoRecord {
    let [source, room, _] = doc.mixer_snapshot().channels.try_into().unwrap();
    edit(
        doc,
        MixerEdit::MoveEntryTo {
            target: room.pre[0].id.clone(),
            channel: source.id,
            tap: MixerTap::Post,
            index,
        },
    )
}

fn group(doc: &mut ProjectDocument, after: usize, count: usize) {
    let source = &doc.mixer_snapshot().channels[0];
    let effect = doc.copy_effect(&source.post[0].id).unwrap();
    edit(
        doc,
        MixerEdit::PasteChainEntries {
            channel: source.id.clone(),
            tap: MixerTap::Post,
            after: Some(source.post[after].id.clone()),
            entries: vec![MixerEntryTransfer::Effect { effect }; count],
        },
    );
}

#[test]
fn both_interior_boundaries_release_the_same_order_but_first_row_never_starts_a_proof() {
    let run = |before| {
        let mut doc = study();
        let (mut proof, anchor, _) = insert_middle(&mut doc, before);
        movement(&mut doc, 1);
        assert!(proof.advance(&doc));
        group(&mut doc, 0, 2);
        assert!(proof.advance(&doc));
        edit(&mut doc, MixerEdit::RemoveEntry { target: anchor });
        let projected = proof.release(&doc).unwrap();
        (
            projected.project().unwrap().checked_save_xml().unwrap(),
            doc.project().unwrap().checked_save_xml().unwrap(),
        )
    };
    assert_eq!(run(true), run(false));

    let mut doc = study();
    let prior = doc.publication();
    let revision = doc.revision();
    let source = &doc.mixer_snapshot().channels[0];
    let first = source.post[0].id.clone();
    let effect = doc.copy_effect(&first).unwrap();
    edit(
        &mut doc,
        MixerEdit::PasteEffectBefore {
            channel: source.id.clone(),
            tap: MixerTap::Post,
            before: first.clone(),
            effect,
        },
    );
    assert_eq!(doc.mixer_snapshot().channels[0].post[1].id, first);
    assert!(PendingMixerDependency::start(&doc, &prior, revision).is_none());
}

#[test]
fn projection_omits_only_the_anchor_and_has_no_edit_or_replay_authority() {
    for count in [1, 2, 5] {
        let mut doc = study();
        let plan = doc.to_realtime_engine_plan().unwrap();
        let layout = doc.prepare_cold_mixer_routing(&plan).unwrap();
        let (mut proof, anchor, _) = insert(&mut doc);
        assert!(doc.live_mixer_routing_update(&layout).is_err());
        let undo_move = movement(&mut doc, 1);
        let revision = doc.revision();
        let state = doc.history_state();
        let mut expected = doc.mixer_snapshot();
        assert_eq!(expected.channels[0].post.remove(2).id, anchor);
        assert!(proof.advance(&doc));
        assert_eq!(doc.history_state(), state);
        group(&mut doc, 0, count);
        assert!(proof.advance(&doc));
        let group_state = doc.history_state();
        let undo = edit(&mut doc, MixerEdit::RemoveEntry { target: anchor });
        let authored = doc.mixer_snapshot();
        let xml = doc.project().unwrap().checked_save_xml().unwrap();
        let final_state = doc.history_state();
        let mut projection = proof.release(&doc).unwrap();
        assert_eq!(projection.document_id(), doc.document_id());
        assert_eq!(projection.revision(), revision);
        assert_ne!(projection.history_state(), state);
        assert_eq!(projection.mixer_snapshot(), expected);
        let mut detached = projection.clone();
        detached.publish_as_one(0);
        assert_eq!(detached.revision(), revision);
        assert_eq!(
            detached.apply_new_project_defaults(&Default::default()),
            Err(EditError::HistoryStateMismatch)
        );
        assert_eq!(detached.mixer_snapshot(), expected);
        let candidate = projection.live_mixer_routing_update(&layout).unwrap();
        assert_eq!(candidate.revision(), revision);
        assert_eq!(candidate.cold_placements().len(), 2);
        assert_eq!(
            doc.live_mixer_routing_update(&layout)
                .unwrap()
                .cold_placements()
                .len(),
            2 + count
        );
        let op = projection.mixer_patch(MixerEdit::RemoveEntry {
            target: expected.channels[0].post[0].id.clone(),
        });
        assert_eq!(
            projection.submit(ProjectOperation::Mixer(op)).unwrap_err(),
            EditError::HistoryStateMismatch
        );
        assert_eq!(
            projection.replay(&undo_move).unwrap_err(),
            EditError::HistoryStateMismatch
        );
        assert_eq!(projection.mixer_snapshot(), expected);
        assert_eq!(doc.history_state(), final_state);
        assert_eq!(doc.revision(), revision + 2);
        assert_eq!(doc.project().unwrap().checked_save_xml().unwrap(), xml);
        let redo = doc.replay(&undo).unwrap();
        assert_eq!(doc.history_state(), group_state);
        assert!(doc.last_placement.is_none());
        doc.replay(&redo.inverse).unwrap();
        assert_eq!(doc.history_state(), final_state);
        assert_eq!(doc.mixer_snapshot(), authored);
        assert!(doc.last_placement.is_none());
    }
}

#[test]
fn wrong_successors_wrong_removal_and_missing_observations_do_not_release() {
    let mut doc = study();
    let (mut proof, _, _) = insert(&mut doc);
    let mut wrong = doc.clone();
    movement(&mut wrong, 2);
    assert!(!proof.advance(&wrong));
    movement(&mut doc, 1);
    assert!(!proof.advance(&doc));

    let mut doc = study();
    let (mut proof, _, _) = insert(&mut doc);
    movement(&mut doc, 1);
    assert!(proof.advance(&doc));
    group(&mut doc, 1, 2);
    assert!(!proof.advance(&doc));

    let mut doc = study();
    let (mut proof, _, _) = insert(&mut doc);
    movement(&mut doc, 1);
    assert!(proof.advance(&doc));
    group(&mut doc, 0, 2);
    assert!(proof.advance(&doc));
    let target = doc.mixer_snapshot().channels[0].post[1].id.clone();
    edit(&mut doc, MixerEdit::RemoveEntry { target });
    assert!(proof.release(&doc).is_none());

    let mut doc = study();
    let (mut proof, _, _) = insert(&mut doc);
    movement(&mut doc, 1);
    group(&mut doc, 0, 2);
    assert!(!proof.advance(&doc));
}

#[test]
fn identical_movers_do_not_bridge_a_branch_and_replay_or_fold_cannot_supply_intent() {
    let mut doc = study();
    let (mut proof, _, _) = insert(&mut doc);
    let mut branch = doc.clone();
    movement(&mut doc, 1);
    movement(&mut branch, 1);
    assert_eq!(branch.mixer_snapshot(), doc.mixer_snapshot());
    assert_eq!(branch.revision(), doc.revision());
    assert_ne!(branch.history_state(), doc.history_state());
    assert!(proof.advance(&doc));
    group(&mut branch, 0, 2);
    assert!(!proof.advance(&branch));

    let mut doc = study();
    let (_, _, undo) = insert(&mut doc);
    let redo = doc.replay(&undo).unwrap();
    let before = doc.publication();
    let base = doc.revision();
    doc.replay(&redo.inverse).unwrap();
    assert!(PendingMixerDependency::start(&doc, &before, base).is_none());

    let mut doc = study();
    let base = doc.revision();
    let before = doc.publication();
    insert(&mut doc);
    insert(&mut doc);
    doc.publish_as_one(base);
    assert!(doc.last_placement.is_none());
    assert!(PendingMixerDependency::start(&doc, &before, base).is_none());
}

#[test]
fn a_folded_replay_cannot_reconnect_a_pending_move() {
    let mut doc = study();
    let base = doc.revision();
    let (mut proof, _, undo) = insert(&mut doc);
    let mut branch = doc.clone();
    let redo = branch.replay(&undo).unwrap();
    branch.replay(&redo.inverse).unwrap();
    branch.publish_as_one(base);
    assert_eq!(branch.history_state(), doc.history_state());
    assert_eq!(branch.revision(), doc.revision());
    assert_ne!(branch.publication(), doc.publication());
    movement(&mut branch, 1);
    assert!(!proof.advance(&branch));
}

#[test]
fn the_engine_plan_records_the_exact_startup_publication() {
    let mut doc = study();
    let plan = doc.to_realtime_engine_plan().unwrap();
    assert_eq!(plan.source_publication(), doc.publication());
    let rev = doc.revision();
    let undo = movement(&mut doc, 1);
    doc.replay(&undo).unwrap();
    doc.publish_as_one(rev - 1);
    assert_eq!(plan.revision, doc.revision());
    assert_eq!(plan.source_state(), &doc.history_state());
    assert_ne!(plan.source_publication(), doc.publication());
}

fn definition(code: &str) -> EffectEdit {
    EffectEdit::Definition {
        name: "Trim".into(),
        inputs: 2,
        outputs: 2,
        modern: true,
        code: code.into(),
        comments: String::new(),
    }
}

const CORRECTED: &str = "aout1 = ain1 * 0.875\naout2 = ain2";

#[test]
fn correction_preserves_original_placement_revisions_and_leaves_the_group_for_last() {
    for count in [1, 2, 5] {
        let mut doc = study();
        let plan = doc.to_realtime_engine_plan().unwrap();
        let layout = doc.prepare_cold_mixer_routing(&plan).unwrap();
        let (mut proof, anchor, _) = insert(&mut doc);
        let first = doc.revision();
        let mut paste = doc.mixer_snapshot();
        paste.channels[0].post[1].name = "Trim".into();
        let undo_move = movement(&mut doc, 1);
        assert!(proof.advance(&doc));
        let mut moved = doc.mixer_snapshot();
        moved.channels[0].post[2].name = "Trim".into();
        group(&mut doc, 0, count);
        assert!(proof.advance(&doc));
        let before = doc.history_state();
        let original = doc.effect_snapshot(&anchor).unwrap();
        let undo = edit(
            &mut doc,
            MixerEdit::EditEffect {
                target: anchor.clone(),
                edits: vec![definition(CORRECTED)],
            },
        );
        let authored = doc.mixer_snapshot();
        let xml = doc.project().unwrap().checked_save_xml().unwrap();
        let state = doc.history_state();
        let publication = doc.publication();
        assert!(proof.is_correction(&doc));
        let (corrected, movement) = proof.release_correction(&doc).unwrap();
        assert_ne!(corrected.history_state(), movement.history_state());
        assert_ne!(corrected.publication(), movement.publication());
        for (mut image, revision, expected) in
            [(corrected, first, paste), (movement, first + 1, moved)]
        {
            assert_eq!(image.document_id(), doc.document_id());
            assert_eq!(image.revision(), revision);
            assert_eq!(image.mixer_snapshot(), expected);
            assert_eq!(
                image.effect_snapshot(&anchor).unwrap(),
                doc.effect_snapshot(&anchor).unwrap()
            );
            let candidate = image.live_mixer_routing_update(&layout).unwrap();
            assert_eq!(candidate.revision(), revision);
            assert_eq!(candidate.cold_placements().len(), 3);
            let op = image.mixer_patch(MixerEdit::RemoveEntry {
                target: anchor.clone(),
            });
            assert_eq!(
                image.submit(ProjectOperation::Mixer(op)).unwrap_err(),
                EditError::HistoryStateMismatch
            );
            assert_eq!(
                image.replay(&undo_move).unwrap_err(),
                EditError::HistoryStateMismatch
            );
            assert_eq!(image.mixer_snapshot(), expected);
        }
        let candidate = doc.live_mixer_routing_update(&layout).unwrap();
        assert_eq!(candidate.revision(), first + 3);
        assert_eq!(candidate.cold_placements().len(), count + 3);
        assert_eq!(doc.project().unwrap().checked_save_xml().unwrap(), xml);
        assert_eq!(doc.publication(), publication);
        assert_eq!(doc.history_state(), state);
        let redo = doc.replay(&undo).unwrap();
        assert_eq!(doc.history_state(), before);
        assert_eq!(doc.effect_snapshot(&anchor).unwrap(), original);
        assert!(doc.last_placement.is_none());
        doc.replay(&redo.inverse).unwrap();
        assert_eq!(doc.history_state(), state);
        assert_eq!(doc.mixer_snapshot(), authored);
        assert_eq!(doc.effect_snapshot(&anchor).unwrap().code, CORRECTED);
        assert!(doc.last_placement.is_none());
    }
}

fn waiting_group() -> (ProjectDocument, PendingMixerDependency, String) {
    let mut doc = study();
    let (mut proof, anchor, _) = insert(&mut doc);
    movement(&mut doc, 1);
    assert!(proof.advance(&doc));
    group(&mut doc, 0, 2);
    assert!(proof.advance(&doc));
    (doc, proof, anchor)
}

fn reject_correction(proof: PendingMixerDependency, doc: &ProjectDocument) {
    assert!(!proof.is_correction(doc));
    assert!(proof.release_correction(doc).is_none());
}

#[test]
fn only_a_single_committed_code_change_on_the_waiting_effect_is_a_correction() {
    for edits in [
        vec![definition("")],
        vec![definition("other"), definition(CORRECTED)],
    ] {
        let (mut doc, proof, target) = waiting_group();
        edit(&mut doc, MixerEdit::EditEffect { target, edits });
        reject_correction(proof, &doc);
    }

    let (mut doc, proof, _) = waiting_group();
    let target = doc.mixer_snapshot().channels[0].post[1].id.clone();
    edit(
        &mut doc,
        MixerEdit::EditEffect {
            target,
            edits: vec![definition(CORRECTED)],
        },
    );
    reject_correction(proof, &doc);

    let (mut doc, proof, target) = waiting_group();
    let before = doc.publication();
    let original = doc.effect_snapshot(&target).unwrap();
    let op = doc.mixer_patch(MixerEdit::EditEffect {
        target: target.clone(),
        edits: vec![EffectEdit::Definition {
            name: original.name,
            inputs: original.inputs,
            outputs: original.outputs,
            modern: original.modern,
            code: original.code,
            comments: original.comments,
        }],
    });
    assert!(doc.submit(ProjectOperation::Mixer(op)).unwrap().is_none());
    assert!(!proof.is_correction(&doc));
    let op = doc.mixer_patch(MixerEdit::EditEffect {
        target,
        edits: vec![definition("bad\0text")],
    });
    assert_eq!(
        doc.submit(ProjectOperation::Mixer(op)).unwrap_err(),
        EditError::InvalidProjectText
    );
    assert_eq!(doc.publication(), before);
    reject_correction(proof, &doc);
}

#[test]
fn identical_corrections_cannot_bridge_a_fork_or_undo_and_redo() {
    let mut doc = study();
    let (mut proof, target, _) = insert(&mut doc);
    movement(&mut doc, 1);
    assert!(proof.advance(&doc));
    let mut fork = doc.clone();
    group(&mut doc, 0, 2);
    group(&mut fork, 0, 2);
    assert!(proof.advance(&doc));
    let correction = MixerEdit::EditEffect {
        target,
        edits: vec![definition(CORRECTED)],
    };
    edit(&mut fork, correction.clone());
    let undo = edit(&mut doc, correction);
    assert_eq!(doc.revision(), fork.revision());
    assert_eq!(
        doc.project().unwrap().checked_save_xml().unwrap(),
        fork.project().unwrap().checked_save_xml().unwrap()
    );
    assert!(!proof.is_correction(&fork));
    assert!(proof.is_correction(&doc));
    let redo = doc.replay(&undo).unwrap();
    doc.replay(&redo.inverse).unwrap();
    reject_correction(proof, &doc);
}

fn disjoint_study() -> ProjectDocument {
    let mut doc = study();
    let master = doc.mixer_snapshot().channels[2].id.clone();
    for _ in 0..2 {
        edit(
            &mut doc,
            MixerEdit::AddEffect {
                channel: master.clone(),
                tap: MixerTap::Pre,
                edits: vec![definition(CORRECTED)],
            },
        );
    }
    doc
}

fn single(doc: &ProjectDocument, index: usize, tap: MixerTap, after: Option<String>) -> MixerEdit {
    let snapshot = doc.mixer_snapshot();
    MixerEdit::PasteEffect {
        channel: snapshot.channels[index].id.clone(),
        tap,
        after,
        effect: doc.copy_effect(&snapshot.channels[0].post[0].id).unwrap(),
    }
}

#[test]
fn independent_projection_preserves_the_pasted_key_and_disjoint_chain_through_both_resolutions() {
    for correct in [false, true] {
        for (index, before) in [(0, true), (1, true), (1, false), (2, false)] {
            let mut doc = disjoint_study();
            let mut expected = doc.mixer_snapshot();
            let first = doc.revision() + 1;
            let (mut proof, target, _) = insert(&mut doc);
            let mut pasted = doc.mixer_snapshot();
            movement(&mut doc, 1);
            assert!(proof.advance(&doc));
            let mut moved = doc.mixer_snapshot();
            group(&mut doc, 0, 2);
            assert!(proof.advance(&doc));

            let master = &expected.channels[2];
            let paste = if before {
                MixerEdit::PasteEffectBefore {
                    channel: master.id.clone(),
                    tap: MixerTap::Pre,
                    before: master.pre[index].id.clone(),
                    effect: doc.copy_effect(&expected.channels[0].post[0].id).unwrap(),
                }
            } else {
                let after = (index == 1).then(|| master.pre[0].id.clone());
                single(&doc, 2, MixerTap::Pre, after)
            };
            let undo = edit(&mut doc, paste);
            let authored = doc.mixer_snapshot();
            let inserted = authored.channels[2].pre[index].clone();
            for image in [&mut expected, &mut pasted, &mut moved] {
                assert!(
                    image.channels[2]
                        .pre
                        .iter()
                        .all(|entry| entry.id != inserted.id)
                );
                image.channels[2].pre.insert(index, inserted.clone());
            }
            let publication = doc.publication();
            let state = doc.history_state();
            let xml = doc.project().unwrap().checked_save_xml().unwrap();
            let mut independent = proof.advance_independent(&doc).unwrap();
            assert_eq!(independent.revision(), first);
            assert_eq!(independent.mixer_snapshot(), expected);
            assert_eq!(
                independent.effect_snapshot(&inserted.id).unwrap(),
                doc.effect_snapshot(&inserted.id).unwrap()
            );
            assert_eq!(
                independent.replay(&undo).unwrap_err(),
                EditError::HistoryStateMismatch
            );
            assert_eq!(doc.mixer_snapshot(), authored);
            assert_eq!(doc.publication(), publication);
            assert_eq!(doc.history_state(), state);
            assert_eq!(doc.project().unwrap().checked_save_xml().unwrap(), xml);

            let resolution = if correct {
                MixerEdit::EditEffect {
                    target,
                    edits: vec![definition(CORRECTED)],
                }
            } else {
                MixerEdit::RemoveEntry { target }
            };
            let undo_resolution = edit(&mut doc, resolution);
            let resolved = doc.mixer_snapshot();
            let resolved_state = doc.history_state();
            let movement = if correct {
                pasted.channels[0].post[1].name = "Trim".into();
                moved.channels[0].post[2].name = "Trim".into();
                let (corrected, movement) = proof.release_correction(&doc).unwrap();
                assert_eq!(corrected.revision(), first + 1);
                assert_eq!(corrected.mixer_snapshot(), pasted);
                movement
            } else {
                moved.channels[0].post.remove(2);
                proof.release(&doc).unwrap()
            };
            assert_eq!(movement.revision(), first + 2);
            assert_eq!(movement.mixer_snapshot(), moved);
            assert_eq!(
                movement.effect_snapshot(&inserted.id).unwrap(),
                doc.effect_snapshot(&inserted.id).unwrap()
            );
            assert_eq!(doc.revision(), first + 4);
            assert_eq!(doc.mixer_snapshot(), resolved);
            assert_eq!(resolved.channels[2], expected.channels[2]);
            assert_eq!(
                resolved.channels[0].post[1..3],
                authored.channels[0].post[1..3]
            );
            let redo = doc.replay(&undo_resolution).unwrap();
            assert_eq!(doc.history_state(), state);
            assert_eq!(doc.mixer_snapshot(), authored);
            doc.replay(&redo.inverse).unwrap();
            assert_eq!(doc.history_state(), resolved_state);
            assert_eq!(doc.mixer_snapshot(), resolved);
        }
    }
}

#[test]
fn dependent_or_replayed_pastes_cannot_pose_as_an_independent_effect() {
    for (channel, tap) in [(0, MixerTap::Post), (1, MixerTap::Pre)] {
        let (mut doc, mut proof, _) = waiting_group();
        let paste = single(&doc, channel, tap, None);
        edit(&mut doc, paste);
        assert!(proof.advance_independent(&doc).is_none());
    }

    let (mut doc, mut proof, target) = waiting_group();
    let paste = single(&doc, 2, MixerTap::Pre, None);
    let undo = edit(&mut doc, paste.clone());
    let redo = doc.replay(&undo).unwrap();
    doc.replay(&redo.inverse).unwrap();
    assert!(proof.advance_independent(&doc).is_none());
    edit(&mut doc, MixerEdit::RemoveEntry { target });
    assert!(proof.release(&doc).is_none());

    let (mut doc, mut proof, target) = waiting_group();
    let paste = single(&doc, 2, MixerTap::Pre, None);
    let undo = edit(&mut doc, paste);
    assert!(proof.advance_independent(&doc).is_some());
    let redo = doc.replay(&undo).unwrap();
    doc.replay(&redo.inverse).unwrap();
    edit(&mut doc, MixerEdit::RemoveEntry { target });
    assert!(proof.release(&doc).is_none());

    let (mut doc, mut proof, target) = waiting_group();
    let paste = single(&doc, 2, MixerTap::Pre, None);
    edit(&mut doc, paste.clone());
    assert!(proof.advance_independent(&doc).is_some());
    edit(&mut doc, paste);
    assert!(proof.advance_independent(&doc).is_none());
    edit(&mut doc, MixerEdit::RemoveEntry { target });
    assert!(proof.release(&doc).is_none());
}

mod supersession;
