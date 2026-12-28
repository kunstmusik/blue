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
    let undo = edit(
        doc,
        MixerEdit::PasteEffect {
            channel: source.id.clone(),
            tap: MixerTap::Post,
            after: Some(source.post[0].id.clone()),
            effect,
        },
    );
    assert!(PendingMixerDependency::start(doc, &prior, base - 1).is_none());
    assert!(PendingMixerDependency::start(doc, &Publication::default(), base).is_none());
    let pending = PendingMixerDependency::start(doc, &prior, base).unwrap();
    (
        pending,
        doc.mixer_snapshot().channels[0].post[1].id.clone(),
        undo,
    )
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
