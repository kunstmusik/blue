//! One scheduled Generic assignment. No project text travels with retirement.
use super::*;
use blue_data::project::{ArrangementEdit, LiveOrchestraPlan};
use blue_host::engine::OrchestraApplied;

fn arrange(doc: &mut ProjectDocument, edit: ArrangementEdit) -> ProjectChange {
    doc.submit(ProjectOperation::Arrangement(doc.arrangement_patch(edit)))
        .unwrap()
        .unwrap()
}

fn withdraw(doc: &mut ProjectDocument, plan: &LiveOrchestraPlan, remove: bool) -> ProjectChange {
    let target = plan.owner().to_opaque_id();
    let edit = if remove {
        ArrangementEdit::Remove { target }
    } else {
        ArrangementEdit::SetEnabled {
            target,
            enabled: false,
        }
    };
    arrange(doc, edit)
}

#[test]
fn owner_change_is_bound_to_the_original_pass_assignment_and_score() {
    for remove in [false, true] {
        let mut doc = dry_score(1, 18);
        let writer = doc.to_realtime_engine_plan().unwrap();
        let plan = doc.prepare_writable_live_orchestra(&writer, false).unwrap();
        let other = doc.prepare_writable_live_orchestra(&writer, false).unwrap();
        assert!(plan.prepare_owner_change(&doc).is_err());
        let mut foreign = dry_score(1, 18);
        let foreign_writer = foreign.to_realtime_engine_plan().unwrap();
        let foreign_plan = foreign
            .prepare_writable_live_orchestra(&foreign_writer, false)
            .unwrap();
        withdraw(&mut foreign, &foreign_plan, remove);
        assert!(plan.prepare_owner_change(&foreign).is_err());

        change_body(&mut doc, "unfinished draft".into());
        let pending = doc.project().unwrap().save_xml();
        let original = doc.history_state();
        let off = withdraw(&mut doc, &plan, remove);
        let xml = doc.project().unwrap().save_xml();
        let state = doc.history_state();
        let change = plan.prepare_owner_change(&doc).unwrap();
        assert!(!change.active());
        assert_eq!(change.revision(), doc.revision());
        plan.check_owner_change(&change, plan.score()).unwrap();
        assert!(other.check_owner_change(&change, other.score()).is_err());
        let mut stale = plan.score().clone();
        stale.revision = change.revision();
        assert!(plan.check_owner_change(&change, &stale).is_err());
        assert_eq!(doc.history_state(), state);
        assert_eq!(doc.project().unwrap().save_xml(), xml);
        if remove {
            let mut substitute = doc.clone();
            arrange(&mut substitute, ArrangementEdit::AddAt { id: "1".into() });
            assert!(plan.prepare_owner_change(&substitute).is_err());
        }
        doc.replay(&off.inverse).unwrap();
        let restored = plan.prepare_owner_change(&doc).unwrap();
        assert!(restored.active());
        plan.check_owner_change(&restored, plan.score()).unwrap();
        assert_eq!(doc.history_state(), original);
        assert_eq!(doc.project().unwrap().save_xml(), pending);
        move_note(&mut doc, 11.);
        let changed = plan.prepare_owner_change(&doc).unwrap();
        assert!(plan.check_owner_change(&changed, plan.score()).is_err());
    }
}

#[test]
fn direct_assignment_can_retire_but_renumbering_cannot_retarget_it() {
    let mut doc = ProjectDocument::default();
    assert!(doc.load_xml(FIXTURE, "direct.blue", "direct").ok);
    let plan = doc.prepare_live_orchestra().unwrap();
    let removed = withdraw(&mut doc, &plan, true);
    let change = plan.prepare_owner_change(&doc).unwrap();
    assert!(!change.active());
    plan.check_owner_change(&change, plan.score()).unwrap();
    doc.replay(&removed.inverse).unwrap();
    assert!(plan.prepare_owner_change(&doc).unwrap().active());
    arrange(
        &mut doc,
        ArrangementEdit::Renumber {
            target: plan.owner().to_opaque_id(),
            id: "2".into(),
        },
    );
    assert!(plan.prepare_owner_change(&doc).is_err());
}

#[test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY, and shared-host Csound"]
fn withdrawal_skips_an_attack_keeps_the_tail_and_restores_only_future_notes_pcm() {
    let mut doc = dry_score(1, 14);
    // Leave just C at beat 24. Move its simultaneous companion beyond capture.
    let roll = doc.piano_roll_targets()[0].id.clone();
    let note = doc.piano_roll(&roll).unwrap().notes[3].clone();
    let edit = doc.piano_roll_patch(
        roll,
        PianoRollEdit::MoveNote {
            index: 3,
            start: 30.,
            octave: note.octave,
            scale_degree: note.scale_degree,
        },
    );
    doc.submit(ProjectOperation::PianoRoll(edit))
        .unwrap()
        .unwrap();
    let writer = doc.to_realtime_engine_plan().unwrap();
    let plan = doc.prepare_writable_live_orchestra(&writer, false).unwrap();
    let root = CaptureDirectory::new();
    let path = root.0.join("owner.pcm");
    let mut session =
        EngineSession::start_live_orchestra_with_plan(root.config(&path), &plan, &writer, 1)
            .unwrap();
    let start = wait_beat(&mut session, 1.);
    // Retain a confirmed body distinct from both startup and editor text.
    change_body(
        &mut doc,
        plan.authored_body().replace("p5, p4", "p5, p4 + 550"),
    );
    let OrchestraApplied::Applied {
        request: body,
        frame: applied,
        ..
    } = session
        .replace_orchestra(plan.prepare_replacement(&doc, false).unwrap())
        .unwrap()
    else {
        panic!("body was not installed")
    };
    change_body(&mut doc, "unfinished draft".into());
    let removed = withdraw(&mut doc, &plan, true);
    let mut previous = applied;
    for active in [false, true] {
        if active {
            wait_beat(&mut session, 12.);
            doc.replay(&removed.inverse).unwrap();
        }
        let change = plan.prepare_owner_change(&doc).unwrap();
        assert_eq!(change.active(), active);
        let desired = Arc::new(AtomicU32::new(change.revision()));
        let (
            OrchestraApplied::Applied {
                request,
                frame: ack,
                ..
            },
            sounding,
        ) = session
            .set_current_orchestra_owner(change, desired)
            .unwrap()
        else {
            panic!("dispatch did not change")
        };
        assert_eq!(sounding, body);
        assert!(ack >= previous);
        assert!(ack < start.origin_frame + frame(if active { 24. } else { 9. }) as u64);
        previous = ack;
        let state = wait_beat(&mut session, if active { 26. } else { 10. });
        assert_eq!(state.run_token, start.run_token);
        assert_eq!(state.origin_frame, start.origin_frame);
        let orchestra = state.orchestra.unwrap();
        assert_eq!(orchestra.owner_request, request);
        assert_eq!(orchestra.active, active);
        assert_eq!(orchestra.sounding_request, body);
    }
    session.stop().unwrap();

    let events = &plan.score().events;
    let [a, b, c] = [0, 1, 2].map(|i| events[i].pfields[3]);
    let expected = 0.12 * 10_f64.powf(-9. / 20.);
    for side in 0..2 {
        let samples = read_channel(&path, side);
        let pcm = &samples[start.origin_frame as usize..];
        for beat in [0.3, 7., 9.5, 13., 15., 19., 24.08] {
            for hz in [a, b, c, a + 550., b + 550., c + 550.] {
                let audible = (beat < 14. && hz == a) || (beat > 24. && hz == c + 550.);
                let actual = gain(pcm, frame(beat), 0.08, hz);
                let target = if audible { expected } else { 0. };
                assert!(
                    (actual - target).abs() < 0.001,
                    "side {side} beat {beat} {hz} Hz: {actual} vs {target}"
                );
            }
        }
        for range in [frame(14.1)..frame(23.9), frame(24.9)..frame(25.8)] {
            assert!(
                pcm[range].iter().all(|v| v.abs() < 1e-8),
                "unexpected attack on side {side}"
            );
        }
    }
}

fn restore_assignment(
    doc: &mut ProjectDocument,
    plan: &LiveOrchestraPlan,
    off: &ProjectChange,
    undo: bool,
) {
    if undo {
        doc.replay(&off.inverse).unwrap();
    } else {
        arrange(
            doc,
            ArrangementEdit::SetEnabled {
                target: plan.owner().to_opaque_id(),
                enabled: true,
            },
        );
    }
}

#[test]
fn promoted_source_link_preserves_writer_and_pending_body_identity() {
    for undo in [false, true] {
        let mut doc = dry_score(1, 14);
        let writer = doc.to_realtime_engine_plan().unwrap();
        let plan = doc.prepare_writable_live_orchestra(&writer, false).unwrap();
        change_body(
            &mut doc,
            plan.authored_body().replace("p5, p4", "p5, p4 + 550"),
        );
        let off = withdraw(&mut doc, &plan, false);
        restore_assignment(&mut doc, &plan, &off, undo);
        let xml = doc.project().unwrap().save_xml();
        let enabled = plan.prepare_owner_change(&doc).unwrap();
        assert!(enabled.active());
        plan.check_owner_change(&enabled, plan.score()).unwrap();
        assert!(plan.matches_assignment_dependencies(&doc));
        let pending = plan.prepare_replacement(&doc, false).unwrap();
        assert_eq!(enabled.history_state(), doc.history_state());
        assert_eq!(pending.history_state(), enabled.history_state());
        assert_ne!(pending.source(), plan.source());
        plan.check_replacement(&pending, plan.score()).unwrap();
        assert_eq!(doc.project().unwrap().save_xml(), xml);
        move_note(&mut doc, 11.);
        let moved = plan.note_move_score(&doc).unwrap();
        assert_eq!(
            moved.note_move_from(plan.score()).unwrap().new_start_beat,
            11.
        );
    }
}

#[test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY, and shared-host Csound"]
fn restored_owner_requires_explicit_apply_on_the_exact_branch_then_allows_note_moves_pcm() {
    for undo in [false, true] {
        let mut doc = dry_score(1, 14);
        let writer = doc.to_realtime_engine_plan().unwrap();
        let plan = doc.prepare_writable_live_orchestra(&writer, false).unwrap();
        let root = CaptureDirectory::new();
        let path = root.0.join("enable.pcm");
        let mut session =
            EngineSession::start_live_orchestra_with_plan(root.config(&path), &plan, &writer, 1)
                .unwrap();
        let start = wait_beat(&mut session, 1.);
        let mut fork = doc.clone();
        change_body(
            &mut doc,
            plan.authored_body().replace("p5, p4", "p5, p4 + 550"),
        );
        change_body(
            &mut fork,
            plan.authored_body().replace("p5, p4", "p5, p4 + 330"),
        );
        let off = withdraw(&mut doc, &plan, false);
        let other_off = withdraw(&mut fork, &plan, false);
        for enabled in [false, true] {
            if enabled {
                restore_assignment(&mut doc, &plan, &off, undo);
                restore_assignment(&mut fork, &plan, &other_off, undo);
            }
            let change = plan.prepare_owner_change(&doc).unwrap();
            assert_eq!(change.active(), enabled);
            let desired = Arc::new(AtomicU32::new(change.revision()));
            let (receipt, base) = session
                .set_current_orchestra_owner(change, desired)
                .unwrap();
            assert!(matches!(receipt, OrchestraApplied::Applied { .. }));
            assert_eq!(base, 0);
            let state = session.scheduled_state().unwrap().orchestra.unwrap();
            assert_eq!(state.active, enabled);
            assert_eq!(state.sounding_request, 0);
        }
        assert_eq!(doc.revision(), fork.revision());
        assert_ne!(doc.history_state(), fork.history_state());
        let rejected = session.replace_orchestra(plan.prepare_replacement(&fork, false).unwrap());
        assert!(
            matches!(rejected, Err(DeliveryError::InvalidInput(_))),
            "{rejected:?}"
        );
        let (receipt, base) = session
            .replace_orchestra_with_base(
                plan.prepare_replacement(&doc, false).unwrap(),
                Arc::new(AtomicU32::new(doc.revision())),
            )
            .unwrap();
        assert_eq!(base, 0);
        let OrchestraApplied::Applied { request, .. } = receipt else {
            panic!("explicit Apply did not install the restored branch's body");
        };
        move_note(&mut doc, 11.);
        session
            .publish_scheduled(plan.note_move_score(&doc).unwrap())
            .unwrap();
        let last = wait_beat(&mut session, 13.);
        assert_eq!(last.run_token, start.run_token);
        assert_eq!(last.applied_revision, doc.revision());
        assert_eq!(last.orchestra.unwrap().sounding_request, request);
        session.stop().unwrap();
        let held = plan.score().events[0].pfields[3];
        let moved = plan.score().events[1].pfields[3];
        let amplitude = 0.12 * 10_f64.powf(-9. / 20.);
        for side in 0..2 {
            let pcm = read_channel(&path, side);
            let pcm = &pcm[start.origin_frame as usize..];
            for beat in [9.5, 11.5] {
                for (pitch, expected) in [
                    (held, amplitude),
                    (moved, 0.),
                    (moved + 330., 0.),
                    (moved + 550., if beat > 11. { amplitude } else { 0. }),
                ] {
                    let actual = gain(pcm, frame(beat), 0.12, pitch);
                    assert!(
                        (actual - expected).abs() < 0.001,
                        "undo {undo} side {side} beat {beat} pitch {pitch}: {actual} vs {expected}"
                    );
                }
            }
        }
    }
}
