//! Ordered Master Pre [A, B, C], Post [D, E]. Same-name processors force
//! the proof and these expectations to distinguish runtime keys.
use super::*;

fn master() -> ProjectDocument {
    let mut doc = disjoint_study();
    let channel = doc.mixer_snapshot().channels[2].id.clone();
    for tap in [MixerTap::Pre, MixerTap::Post, MixerTap::Post] {
        edit(
            &mut doc,
            MixerEdit::AddEffect {
                channel: channel.clone(),
                tap,
                edits: vec![definition(CORRECTED)],
            },
        );
    }
    doc
}

fn paste(
    doc: &mut ProjectDocument,
    channel: usize,
    tap: MixerTap,
    after: Option<String>,
) -> Option<PendingMixerDependency> {
    let mut donor = doc.clone();
    edit(
        &mut donor,
        MixerEdit::AddEffect {
            channel: doc.mixer_snapshot().channels[0].id.clone(),
            tap: MixerTap::Pre,
            edits: vec![],
        },
    );
    let effect = donor
        .copy_effect(&donor.mixer_snapshot().channels[0].pre[0].id)
        .unwrap();
    let before = doc.publication();
    let revision = doc.revision();
    let channel = doc.mixer_snapshot().channels[channel].id.clone();
    edit(
        doc,
        MixerEdit::PasteEffect {
            channel,
            tap,
            after,
            effect,
        },
    );
    PendingMixerDependency::start(doc, &before, revision)
}

fn append(doc: &mut ProjectDocument) -> PendingMixerDependency {
    paste(doc, 2, MixerTap::Post, None).unwrap()
}

fn relocate(doc: &mut ProjectDocument, source: usize, index: usize) -> UndoRecord {
    let master = &doc.mixer_snapshot().channels[2];
    edit(
        doc,
        MixerEdit::MoveEntryTo {
            target: master.pre[source].id.clone(),
            channel: master.id.clone(),
            tap: MixerTap::Post,
            index,
        },
    )
}

fn both_moves(doc: &mut ProjectDocument) -> PendingMixerDependency {
    let mut proof = append(doc);
    relocate(doc, 2, 2);
    assert!(proof.advance(doc));
    assert!(!proof.awaiting_resolution());
    relocate(doc, 1, 3);
    assert!(proof.advance(doc));
    assert!(proof.awaiting_resolution());
    assert!(!proof.superseded());
    proof
}

fn remove(doc: &mut ProjectDocument, index: usize) -> UndoRecord {
    let target = doc.mixer_snapshot().channels[2].post[index].id.clone();
    edit(doc, MixerEdit::RemoveEntry { target })
}

#[test]
fn remove_first_mover_then_publish_only_the_correction_if_needed_before_the_current_view() {
    for correct in [false, true] {
        let mut doc = master();
        let plan = doc.to_realtime_engine_plan().unwrap();
        let layout = doc.prepare_cold_mixer_routing(&plan).unwrap();
        let mut expected = doc.mixer_snapshot();
        let first = expected.channels[2].pre.remove(2);
        let slot = doc.revision() + 1;
        let mut proof = both_moves(&mut doc);
        assert_eq!(doc.mixer_snapshot().channels[2].post[2], first);
        let anchor = doc.mixer_snapshot().channels[2].post[4].id.clone();
        let undo_cut = remove(&mut doc, 2);
        let before = doc.mixer_snapshot();
        let xml = doc.project().unwrap().checked_save_xml().unwrap();
        let publication = doc.publication();
        let state = doc.history_state();
        let mut removal = proof.advance_independent(&doc).unwrap();
        assert!(proof.superseded());
        assert!(!proof.awaiting_resolution());
        assert_eq!(removal.revision(), slot);
        assert_eq!(removal.document_id(), doc.document_id());
        assert_ne!(removal.publication(), publication);
        assert_eq!(removal.mixer_snapshot(), expected);
        assert_eq!(
            removal
                .live_mixer_routing_update(&layout)
                .unwrap()
                .revision(),
            slot
        );
        assert_eq!(
            removal.replay(&undo_cut).unwrap_err(),
            EditError::HistoryStateMismatch
        );
        let op = removal.mixer_patch(MixerEdit::RemoveEntry {
            target: expected.channels[2].pre[1].id.clone(),
        });
        assert_eq!(
            removal.submit(ProjectOperation::Mixer(op)).unwrap_err(),
            EditError::HistoryStateMismatch
        );
        assert_eq!(doc.publication(), publication);
        assert_eq!(doc.history_state(), state);
        assert_eq!(doc.project().unwrap().checked_save_xml().unwrap(), xml);

        let undo = if correct {
            edit(
                &mut doc,
                MixerEdit::EditEffect {
                    target: anchor.clone(),
                    edits: vec![definition(CORRECTED)],
                },
            )
        } else {
            remove(&mut doc, 3)
        };
        assert_eq!(proof.is_correction(&doc), correct);
        let final_state = doc.history_state();
        let publication = doc.publication();
        match proof.release_superseded(&doc).unwrap() {
            SupersededMixerRelease::Current => assert!(!correct),
            SupersededMixerRelease::Corrected(mut image) => {
                assert!(correct);
                expected.channels[2]
                    .post
                    .push(doc.mixer_snapshot().channels[2].post[3].clone());
                assert_eq!(image.mixer_snapshot(), expected);
                assert_eq!(
                    image.effect_snapshot(&anchor).unwrap(),
                    doc.effect_snapshot(&anchor).unwrap()
                );
                assert_eq!(image.revision(), slot + 1);
                assert_eq!(
                    image.live_mixer_routing_update(&layout).unwrap().revision(),
                    slot + 1
                );
                assert_eq!(
                    image.replay(&undo).unwrap_err(),
                    EditError::HistoryStateMismatch
                );
            }
        }
        let survivor = expected.channels[2].pre.remove(1);
        expected.channels[2].post.insert(2, survivor);
        assert_eq!(doc.mixer_snapshot(), expected);
        assert_eq!(doc.revision(), slot + 4);
        assert_eq!(
            doc.live_mixer_routing_update(&layout).unwrap().revision(),
            slot + 4
        );
        assert_eq!(doc.history_state(), final_state);
        assert_eq!(doc.publication(), publication);
        let redo = doc.replay(&undo).unwrap();
        assert_eq!(doc.history_state(), state);
        assert_eq!(doc.mixer_snapshot(), before);
        doc.replay(&redo.inverse).unwrap();
        assert_eq!(doc.history_state(), final_state);
        assert_eq!(doc.mixer_snapshot(), expected);
    }
}

#[test]
fn append_and_interior_proofs_cannot_exchange_move_kinds() {
    let mut doc = master();
    assert!(paste(&mut doc, 2, MixerTap::Pre, None).is_none());
    assert!(paste(&mut doc, 1, MixerTap::Post, None).is_none());

    let mut doc = master();
    let after = doc.mixer_snapshot().channels[2].post[0].id.clone();
    let mut proof = paste(&mut doc, 2, MixerTap::Post, Some(after)).unwrap();
    relocate(&mut doc, 2, 1);
    assert!(!proof.advance(&doc));

    let mut doc = master();
    let mut proof = append(&mut doc);
    let snapshot = doc.mixer_snapshot();
    edit(
        &mut doc,
        MixerEdit::MoveEntryTo {
            target: snapshot.channels[1].pre[0].id.clone(),
            channel: snapshot.channels[2].id.clone(),
            tap: MixerTap::Post,
            index: 2,
        },
    );
    assert!(!proof.advance(&doc));
}

#[test]
fn same_strip_move_restores_the_survivor_on_either_side_of_the_removed_row() {
    for (first, second) in [(0, 1), (1, 1), (2, 0)] {
        let mut doc = master();
        let mut expected = doc.mixer_snapshot();
        expected.channels[2].pre.remove(first);
        let mut proof = append(&mut doc);
        for (source, index) in [(first, 2), (second, 3)] {
            let target = doc.mixer_snapshot().channels[2].pre[source].id.clone();
            edit(
                &mut doc,
                MixerEdit::MoveEntry {
                    target,
                    tap: MixerTap::Post,
                    index,
                },
            );
            assert!(proof.advance(&doc));
        }
        remove(&mut doc, 2);
        let removal = proof.advance_independent(&doc).unwrap();
        assert_eq!(removal.mixer_snapshot(), expected);
        remove(&mut doc, 3);
        assert!(matches!(
            proof.release_superseded(&doc),
            Some(SupersededMixerRelease::Current)
        ));
    }
}

#[test]
fn wrong_successor_or_removed_key_consumes_the_proof() {
    for (first, second, index) in [(2, 1, 2), (2, 1, 4)] {
        let mut doc = master();
        let mut proof = append(&mut doc);
        relocate(&mut doc, first, 2);
        assert!(proof.advance(&doc));
        relocate(&mut doc, second, index);
        assert!(!proof.advance(&doc));
        remove(&mut doc, 2);
        assert!(proof.advance_independent(&doc).is_none());
    }
    for index in [0, 3, 4] {
        let mut doc = master();
        let mut proof = both_moves(&mut doc);
        remove(&mut doc, index);
        assert!(proof.advance_independent(&doc).is_none());
        assert!(!proof.superseded());
    }

    let mut doc = master();
    let target = doc.mixer_snapshot().channels[2].pre[2].id.clone();
    edit(
        &mut doc,
        MixerEdit::SetEntryEnabled {
            target,
            enabled: false,
        },
    );
    let mut proof = append(&mut doc);
    relocate(&mut doc, 2, 2);
    assert!(!proof.advance(&doc));
}

#[test]
fn replay_and_equal_forks_never_resolve_a_superseded_move() {
    for replay in [false, true] {
        let mut doc = master();
        let mut proof = both_moves(&mut doc);
        let mut fork = doc.clone();
        let undo = remove(&mut doc, 2);
        proof.advance_independent(&doc).unwrap();
        if replay {
            let redo = doc.replay(&undo).unwrap();
            doc.replay(&redo.inverse).unwrap();
        } else {
            remove(&mut fork, 2);
            assert_eq!(doc.mixer_snapshot(), fork.mixer_snapshot());
            assert_eq!(doc.revision(), fork.revision());
            doc = fork;
        }
        remove(&mut doc, 3);
        assert!(proof.release_superseded(&doc).is_none());
    }
    let mut doc = master();
    let mut proof = both_moves(&mut doc);
    remove(&mut doc, 2);
    proof.advance_independent(&doc).unwrap();
    let target = doc.mixer_snapshot().channels[2].post[2].id.clone();
    edit(
        &mut doc,
        MixerEdit::EditEffect {
            target,
            edits: vec![definition("other")],
        },
    );
    assert!(!proof.is_correction(&doc));
    assert!(proof.release_superseded(&doc).is_none());
}

#[test]
fn replay_reverses_only_the_heard_removal_and_preserves_the_authored_moves() {
    for (first, second) in [(0, 1), (1, 1), (2, 1)] {
        let mut doc = master();
        let original = doc.mixer_snapshot();
        let mut audible = original.clone();
        audible.channels[2].pre.remove(first);
        let slot = doc.revision() + 1;
        let mut proof = append(&mut doc);
        for (source, index) in [(first, 2), (second, 3)] {
            relocate(&mut doc, source, index);
            assert!(proof.advance(&doc));
        }
        let moved = doc.mixer_snapshot();
        let mut undo = remove(&mut doc, 2);
        let removed = doc.mixer_snapshot();
        let partial = proof.advance_independent(&doc).unwrap();
        assert_eq!(partial.mixer_snapshot(), audible);
        assert_eq!(partial.revision(), slot);
        for cycle in 0..2 {
            let redo = doc.replay(&undo).unwrap().inverse;
            let publication = doc.publication();
            let mut restored = proof.advance_superseded_replay(&doc).unwrap();
            assert!(proof.superseded() && proof.restored());
            assert_eq!(restored.revision(), slot + 2 * cycle + 1);
            assert_eq!(restored.mixer_snapshot(), original);
            assert_eq!(
                restored.replay(&redo).unwrap_err(),
                EditError::HistoryStateMismatch
            );
            assert_eq!(doc.publication(), publication);
            assert_eq!(doc.mixer_snapshot(), moved);
            assert!(doc.last_placement.is_none());

            undo = doc.replay(&redo).unwrap().inverse;
            let replayed = proof.advance_superseded_replay(&doc).unwrap();
            assert!(proof.superseded() && !proof.restored());
            assert_eq!(replayed.revision(), slot + 2 * cycle + 2);
            assert_eq!(replayed.mixer_snapshot(), audible);
            assert_eq!(doc.mixer_snapshot(), removed);
            assert!(doc.last_placement.is_none());
        }
        let target = removed.channels[2].post[3].id.clone();
        edit(
            &mut doc,
            MixerEdit::EditEffect {
                target,
                edits: vec![definition(CORRECTED)],
            },
        );
        assert!(proof.is_correction(&doc));
        let Some(SupersededMixerRelease::Corrected(image)) = proof.release_superseded(&doc) else {
            panic!("missing correction after redo")
        };
        audible.channels[2]
            .post
            .push(doc.mixer_snapshot().channels[2].post[3].clone());
        assert_eq!(image.mixer_snapshot(), audible);
        assert_eq!(image.revision(), slot + 5);
        assert_eq!(doc.revision(), slot + 8);
    }
}

#[test]
fn replay_requires_the_exact_preceding_publication_even_at_equal_history_states() {
    let mut doc = master();
    let mut proof = both_moves(&mut doc);
    let undo = remove(&mut doc, 2);
    proof.advance_independent(&doc).unwrap();
    let mut fork = doc.clone();
    let redo = doc.replay(&undo).unwrap().inverse;
    proof.advance_superseded_replay(&doc).unwrap();
    let other_redo = fork.replay(&undo).unwrap().inverse;
    assert_ne!(doc.publication(), fork.publication());
    fork.replay(&other_redo).unwrap();
    doc.replay(&redo).unwrap();
    assert_eq!(doc.revision(), fork.revision());
    assert_eq!(doc.history_state(), fork.history_state());
    assert_eq!(doc.mixer_snapshot(), fork.mixer_snapshot());
    assert!(proof.advance_superseded_replay(&fork).is_none());
    assert!(proof.advance_superseded_replay(&doc).is_none());
}

#[test]
fn restoring_the_first_move_cannot_release_either_move_or_recognize_a_new_removal_as_redo() {
    for correction in [false, true] {
        let mut doc = master();
        let mut proof = both_moves(&mut doc);
        let undo = remove(&mut doc, 2);
        let removed = doc.mixer_snapshot();
        proof.advance_independent(&doc).unwrap();
        doc.replay(&undo).unwrap();
        proof.advance_superseded_replay(&doc).unwrap();
        if correction {
            let target = doc.mixer_snapshot().channels[2].post[4].id.clone();
            edit(
                &mut doc,
                MixerEdit::EditEffect {
                    target,
                    edits: vec![definition(CORRECTED)],
                },
            );
            assert!(!proof.is_correction(&doc));
            assert!(proof.release_superseded(&doc).is_none());
        } else {
            remove(&mut doc, 2);
            assert_eq!(doc.mixer_snapshot(), removed);
            assert!(proof.advance_superseded_replay(&doc).is_none());
        }
    }
}
