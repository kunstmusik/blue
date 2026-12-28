use super::*;
use crate::engine::OrchestraApplyStatus as Status;
use blue_data::project::{InstrumentEdit, LiveEdit, MixerEdit, ProjectEdit, ProjectOperation};

#[test]
fn only_definite_voice_refusal_can_retry_the_original_insert_bank() {
    let cancelled = AtomicBool::new(false);
    let refused = || Err::<(), _>(EngineError::UnsupportedCapability("Orchestra declined"));
    assert_eq!(try_voice(Ok(1), &cancelled).unwrap(), Some(1));
    assert_eq!(try_voice(refused(), &cancelled).unwrap(), None);
    assert!(try_voice::<()>(Err(EngineError::Timeout("startup")), &cancelled).is_err());
    assert!(try_voice::<()>(Err(EngineError::Protocol("lost")), &cancelled).is_err());
    cancelled.store(true, Ordering::Release);
    assert!(try_voice(refused(), &cancelled).is_err());
}

#[test]
fn a_confirmed_clip_without_a_voice_waits_for_next_play_only_while_running() {
    let doc = dry_shared_project();
    let target = doc.instrument_targets().remove(0);
    let status = |p: &Player| p.orchestra_apply_status(&doc, &target.id, "draft");
    // A declined combined startup leaves an empty queue. An unsupported
    // launcher can have no Orchestra queue at all.
    for queue in [
        None,
        Some(Schedule::new(
            doc.document_id(),
            doc.revision(),
            false,
            None,
        )),
    ] {
        let (mut player, _, _performer) = starting(&doc);
        let run = player.server.as_mut().unwrap();
        run.schedule = queue;
        run.launcher.as_mut().unwrap().latest.state = None;
        assert_eq!(status(&player), Status::Unavailable);
        observe_run(
            player.server.as_mut().unwrap().launcher.as_mut().unwrap(),
            1,
        );
        assert!(player.elapsed().is_none());
        assert!(matches!(status(&player), Status::NextPlay(_)));
        assert!(player.orchestra_apply_run().is_none());
        player.stop();
        assert_eq!(status(&player), Status::Unavailable);
    }
}

fn admitted(doc: &ProjectDocument) -> (Player, Performer) {
    let (score, plan) = doc.prepare_clips(false, Default::default()).unwrap();
    let route = shared_inserts(doc, &score, &plan).unwrap().unwrap();
    let voice = shared_voice(doc, &score, &plan, &route.0).unwrap().unwrap();
    let schedule = Schedule::new(doc.document_id(), doc.revision(), false, None);
    let (mut player, ready, performer) = starting(doc);
    let run = player.server.as_mut().unwrap();
    run.schedule = Some(schedule.clone());
    HandOver {
        ready,
        unheard: run.launcher.as_ref().unwrap().unheard.clone(),
    }
    .publish(
        Arc::new(plan.clone()),
        plan.live_state(doc).unwrap(),
        Default::default(),
        Some(route),
    )
    .unwrap();
    player.adopt_live_input();
    assert!(player.orchestra_apply_run().is_none());
    schedule.install_shared(voice).unwrap();
    assert!(player.elapsed().is_none());
    assert!(player.orchestra_apply_run().is_some());
    (player, performer)
}

fn commit_body(
    player: &mut Player,
    doc: &mut ProjectDocument,
    id: &str,
    body: &str,
) -> blue_data::project::ProjectChange {
    let patch = doc.patch(
        None,
        ProjectEdit {
            instrument: Some(InstrumentEdit {
                target: id.into(),
                text: body.into(),
                ..Default::default()
            }),
            ..Default::default()
        },
    );
    let change = doc.submit(ProjectOperation::Text(patch)).unwrap().unwrap();
    assert_eq!(change.inverse.live_edit(), Some(LiveEdit::Orchestra));
    player.reconcile(Some((doc, LiveEdit::Orchestra)));
    assert_eq!(player.clips_status().unwrap().revision, doc.revision());
    change
}

#[test]
fn a_clip_without_a_score_playhead_only_adopts_explicit_confirmed_edits() {
    let mut doc = dry_shared_project();
    let (mut player, _performer) = admitted(&doc);
    let target = doc.instrument_targets().remove(0);
    let id = target.id.as_str();
    let initial = target.text.unwrap();
    let body = initial.replace("p4", "p4 + 55");
    let pass = player.orchestra_apply_run().unwrap();
    assert_eq!(
        player.orchestra_apply_status(&doc, id, &initial),
        Status::Loaded
    );
    assert_eq!(
        player.orchestra_apply_status(&doc, id, &body),
        Status::Modified
    );
    assert!(player.apply_orchestra(&doc, id, &body, &pass).is_err());
    let edited = commit_body(&mut player, &mut doc, id, &body);
    assert!(!player.orchestra_apply_busy());
    assert!(
        player
            .apply_orchestra(&doc, "another", &body, &pass)
            .is_err()
    );
    player.apply_orchestra(&doc, id, &body, &pass).unwrap();
    assert_eq!(
        player.orchestra_apply_status(&doc, id, &body),
        Status::Applying
    );
    assert_eq!(
        player.orchestra_apply_status(&doc, id, "new draft"),
        Status::Modified
    );
    player.finish_test_assignment(Err("invalid definition"));
    assert!(matches!(
        player.orchestra_apply_status(&doc, id, &body),
        Status::Failed(_)
    ));
    assert_eq!(
        player.orchestra_apply_status(&doc, id, &initial),
        Status::Loaded
    );
    player.apply_orchestra(&doc, id, &body, &pass).unwrap();
    player.finish_test_assignment(Ok(1));
    assert_eq!(
        player.orchestra_apply_status(&doc, id, &body),
        Status::Loaded
    );
    doc.replay(&edited.inverse).unwrap();
    player.reconcile(Some((&doc, LiveEdit::Orchestra)));
    assert_eq!(
        player.orchestra_apply_status(&doc, id, &initial),
        Status::Modified
    );
    player.rollback_test_assignment();
    assert_eq!(
        player.orchestra_apply_status(&doc, id, &initial),
        Status::Loaded
    );
    assert!(matches!(
        player.orchestra_apply_status(&doc, id, &body),
        Status::Failed(_)
    ));
}

#[test]
fn a_changed_layout_cancels_the_queued_voice_and_replay_cannot_use_an_old_press() {
    let mut doc = dry_shared_project();
    let (mut player, _performer) = admitted(&doc);
    let target = doc.instrument_targets().remove(0);
    let id = target.id.as_str();
    let body = target.text.unwrap().replace("p4", "p4 + 55");
    let pass = player.orchestra_apply_run().unwrap();
    commit_body(&mut player, &mut doc, id, &body);
    player.apply_orchestra(&doc, id, &body, &pass).unwrap();
    let patch = doc.mixer_patch(MixerEdit::AddSubchannel {});
    let edit = doc.submit(ProjectOperation::Mixer(patch)).unwrap().unwrap();
    let kind = edit.inverse.live_edit().unwrap();
    player.reconcile(Some((&doc, kind)));
    assert!(!player.orchestra_apply_busy());
    assert!(matches!(
        player.orchestra_apply_status(&doc, id, &body),
        Status::NextPlay(_)
    ));
    doc.replay(&edit.inverse).unwrap();
    player.reconcile(Some((&doc, kind)));
    player.apply_orchestra(&doc, id, &body, &pass).unwrap();
    player.stop();
    assert!(pass.load(Ordering::Acquire));
    let (mut next, _next_performer) = admitted(&doc);
    let new_body = body.replace("55", "66");
    commit_body(&mut next, &mut doc, id, &new_body);
    assert!(next.apply_orchestra(&doc, id, &new_body, &pass).is_err());
    assert!(!next.orchestra_apply_busy());
    assert_eq!(next.orchestra_apply_status(&doc, id, &body), Status::Loaded);
}

#[test]
fn parked_project_audio_rebuilds_only_for_a_waiting_body_or_other_outstanding_edits() {
    let mut doc = dry_shared_project();
    let (mut player, _performer) = admitted(&doc);
    player.compiled = Some(Compiled::stand_in(doc.document_id(), &doc.history_state()));
    let status = &mut player
        .server
        .as_mut()
        .unwrap()
        .launcher
        .as_mut()
        .unwrap()
        .latest;
    status.powered = true;
    assert_eq!(
        status.state.as_ref().unwrap().transport,
        ScheduledTransport::Parked
    );
    let target = doc.instrument_targets().remove(0);
    let id = target.id.as_str();
    let body = target.text.unwrap().replace("p4", "p4 + 55");
    let pass = player.orchestra_apply_run().unwrap();
    assert_eq!(
        player.orchestra_apply_status(&doc, id, &body),
        Status::Modified
    );
    assert!(!player.out_of_date(None), "a draft has no committed sound");
    let change = commit_body(&mut player, &mut doc, id, &body);
    assert!(player.out_of_date(None), "committed without Apply");
    player.apply_orchestra(&doc, id, &body, &pass).unwrap();
    assert!(player.out_of_date(None), "unconfirmed");
    player.finish_test_assignment(Err("refused"));
    assert!(player.out_of_date(None), "refused");
    player.apply_orchestra(&doc, id, &body, &pass).unwrap();
    player.finish_test_assignment(Ok(1));
    assert!(!player.out_of_date(None), "confirmed");
    let undo = doc.replay(&change.inverse).unwrap();
    player.reconcile(Some((&doc, LiveEdit::Orchestra)));
    assert!(
        player.out_of_date(None),
        "startup identity but a different voice"
    );
    doc.replay(&undo.inverse).unwrap();
    player.reconcile(Some((&doc, LiveEdit::Orchestra)));
    assert!(!player.out_of_date(None), "redo to the sounding voice");
    player.rollback_test_assignment();
    assert!(
        player.out_of_date(None),
        "startup voice restored after rollback"
    );
    player.mark_waiting();
    player.apply_orchestra(&doc, id, &body, &pass).unwrap();
    player.finish_test_assignment(Ok(2));
    assert!(!player.shared_body_waiting());
    assert!(player.out_of_date(None), "another edit still waits");
}

#[test]
fn a_join_notice_does_not_force_recompilation_after_apply_or_undo() {
    for apply in [true, false] {
        let mut doc = dry_shared_project();
        let (mut player, _performer) = admitted(&doc);
        player.compiled = Some(Compiled::stand_in(doc.document_id(), &doc.history_state()));
        let target = doc.instrument_targets().remove(0);
        let body = target.text.unwrap().replace("p4", "p4 + 55");
        let pass = player.orchestra_apply_run().unwrap();
        let change = commit_body(&mut player, &mut doc, &target.id, &body);
        assert!(player.out_of_date(None));
        // Both Score and Clips report the already-stale join this way.
        player.notify_clip_deferred();
        assert!(player.messages().contains(crate::engine::live::DEFERRED));
        assert!(!player.compiled_waits());
        if apply {
            player
                .apply_orchestra(&doc, &target.id, &body, &pass)
                .unwrap();
            player.finish_test_assignment(Ok(1));
        } else {
            doc.replay(&change.inverse).unwrap();
            player.reconcile(Some((&doc, LiveEdit::Orchestra)));
            assert!(!player.messages().contains(crate::engine::live::DEFERRED));
        }
        assert!(
            !player.out_of_date(None),
            "parked replay should reuse the voice"
        );
    }
}

#[test]
fn a_body_committed_during_admission_waits_for_the_actual_voice_or_a_fresh_run() {
    for admitted in [true, false] {
        let mut doc = dry_shared_project();
        let (score, plan) = doc.prepare_clips(false, Default::default()).unwrap();
        let route = shared_inserts(&doc, &score, &plan).unwrap().unwrap();
        let voice = shared_voice(&doc, &score, &plan, &route.0)
            .unwrap()
            .unwrap();
        let state = plan.live_state(&doc).unwrap();
        let schedule = Schedule::launcher(&doc, false);
        let (mut player, ready, _performer) = starting(&doc);
        player.compiled = Some(Compiled::stand_in(doc.document_id(), &doc.history_state()));
        let run = player.server.as_mut().unwrap();
        run.schedule = Some(schedule.clone());
        let handle = run.launcher.as_mut().unwrap();
        handle.latest.state = None;
        let handover = HandOver {
            ready,
            unheard: handle.unheard.clone(),
        };
        let target = doc.instrument_targets().remove(0);
        let body = target.text.unwrap().replace("p4", "p4 + 55");
        let change = commit_body(&mut player, &mut doc, &target.id, &body);
        assert!(player.out_of_date(None));
        assert!(player.orchestra_apply_run().is_none());
        handover
            .publish(Arc::new(plan), state, Default::default(), Some(route))
            .unwrap();
        player.adopt_live_input();
        if admitted {
            schedule.install_shared(voice).unwrap();
        }
        observe_run(
            player.server.as_mut().unwrap().launcher.as_mut().unwrap(),
            1,
        );
        assert!(player.out_of_date(None));
        assert!(!player.compiled_waits());
        if admitted {
            let pass = player.orchestra_apply_run().unwrap();
            player
                .apply_orchestra(&doc, &target.id, &body, &pass)
                .unwrap();
            player.finish_test_assignment(Ok(1));
            assert!(!player.out_of_date(None));
            player.rollback_test_assignment();
            assert!(player.out_of_date(None));
        } else {
            assert!(player.orchestra_apply_run().is_none());
        }
        doc.replay(&change.inverse).unwrap();
        player.reconcile(Some((&doc, LiveEdit::Orchestra)));
        assert!(!player.out_of_date(None));
    }
}

#[test]
fn undo_to_the_sounding_body_keeps_an_independent_next_play_notice() {
    let mut doc = dry_shared_project();
    let (mut player, _performer) = admitted(&doc);
    player.compiled = Some(Compiled::stand_in(doc.document_id(), &doc.history_state()));
    let target = doc.instrument_targets().remove(0);
    let body = target.text.unwrap().replace("p4", "p4 + 55");
    let change = commit_body(&mut player, &mut doc, &target.id, &body);
    player.note_deferred();
    doc.replay(&change.inverse).unwrap();
    player.reconcile(Some((&doc, LiveEdit::Orchestra)));
    assert!(!player.shared_body_waiting());
    assert!(player.out_of_date(None));
    assert!(player.messages().contains(crate::engine::live::DEFERRED));
}

#[test]
fn a_powered_input_only_pass_reports_next_play_even_without_a_transport_poll() {
    for edit_before_decision in [true, false] {
        let mut doc = dry_shared_project();
        let schedule = Schedule::launcher(&doc, false);
        let (mut player, _, _performer) = starting(&doc);
        player.compiled = Some(Compiled::stand_in(doc.document_id(), &doc.history_state()));
        let run = player.server.as_mut().unwrap();
        run.schedule = Some(schedule.clone());
        let handle = run.launcher.as_mut().unwrap();
        handle.latest.powered = true;
        handle.latest.state = None;
        handle.compiling.store(false, Ordering::Release);
        assert!(handle.latest.input.ready());
        let target = doc.instrument_targets().remove(0);
        let body = target.text.unwrap().replace("p4", "p4 + 55");
        let status = |player: &Player, doc: &ProjectDocument| {
            player.orchestra_apply_status(doc, &target.id, &body)
        };
        assert_eq!(status(&player, &doc), Status::Unavailable);
        if edit_before_decision {
            commit_body(&mut player, &mut doc, &target.id, &body);
        }
        schedule.elect_input_only(&player.log).unwrap();
        if !edit_before_decision {
            commit_body(&mut player, &mut doc, &target.id, &body);
        }
        player.refresh_messages();
        assert!(matches!(status(&player, &doc), Status::NextPlay(_)));
        assert!(player.orchestra_apply_run().is_none());
        assert!(player.messages().contains(crate::engine::live::DEFERRED));
        assert!(player.out_of_date(None));
    }
}
