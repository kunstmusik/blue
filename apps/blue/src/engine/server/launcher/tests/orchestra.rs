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
fn a_confirmed_clip_without_a_voice_has_no_audio_action() {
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
        assert_eq!(status(&player), Status::Unavailable);
        assert!(player.orchestra_apply_run().is_none());
        player.stop();
        assert_eq!(status(&player), Status::Unavailable);
    }
}

fn admitted(doc: &ProjectDocument) -> (Player, Performer) {
    let (score, plan) = doc.prepare_clips(false, Default::default()).unwrap();
    let route = shared_inserts(doc, &score, &plan).unwrap().unwrap();
    let bank = shared_bank(doc, &score, &plan, &route.0).unwrap().unwrap();
    let schedule = Schedule::launcher(doc, false);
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
    schedule.install_shared(bank).unwrap();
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
        let bank = shared_bank(&doc, &score, &plan, &route.0).unwrap().unwrap();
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
            schedule.install_shared(bank).unwrap();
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
fn a_powered_input_only_pass_does_not_confirm_orchestra_voices() {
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
        assert_eq!(status(&player, &doc), Status::Unavailable);
        assert!(player.orchestra_apply_run().is_none());
        assert!(player.messages().contains(crate::engine::live::DEFERRED));
        assert!(player.out_of_date(None));
    }
}

fn reversed_pair() -> ProjectDocument {
    let xml = dry_shared_xml()
        .replace("</arrangement>", r#"
    <instrumentAssignment arrangementId="7" isEnabled="true">
      <instrument type="blue.orchestra.GenericInstrument" enabled="true">
        <name>Shared sine</name>
        <instrumentText>aHigh poscil p5, p4
blueMixerOut aHigh, aHigh</instrumentText>
      </instrument>
    </instrumentAssignment>
    </arrangement>"#)
        .replace("i1 0 3.9 440", "i7 0 3.9 440")
        .replacen("<channel><name>1</name>", r#"<channel association="7"><name>High</name><outChannel>Master</outChannel><level>-9</level><muted>false</muted><solo>false</solo>
        <effectsChain bin="pre"/><effectsChain bin="post"/></channel>
        <channel association="1"><name>Low</name>"#, 1);
    let mut doc = ProjectDocument::default();
    let loaded = doc.load_xml(&xml, "pair.blue", "pair");
    assert!(loaded.ok, "{loaded:?}");
    doc
}

#[test]
fn two_pending_bodies_share_one_fifo_but_only_the_selected_voice_changes() {
    use blue_host::engine::{OrchestraRollback, OrchestraState};
    let mut doc = reversed_pair();
    let (mut player, _performer) = admitted(&doc);
    player.compiled = Some(Compiled::stand_in(doc.document_id(), &doc.history_state()));
    let pass = player.orchestra_apply_run().unwrap();
    let targets = doc.instrument_targets();
    let one = &targets[0].id;
    let seven = &targets[1].id;
    let low = targets[0].text.as_ref().unwrap().replace("p4", "p4 + 55");
    let high = targets[1].text.as_ref().unwrap().replace("p4", "p4 + 88");
    commit_body(&mut player, &mut doc, one, &low);
    let stale = doc.clone();
    let edit = commit_body(&mut player, &mut doc, seven, &high);
    assert!(player.apply_orchestra(&stale, one, &low, &pass).is_err());
    player.apply_orchestra(&doc, seven, &high, &pass).unwrap();
    assert_eq!(
        player.orchestra_apply_status(&doc, one, &low),
        Status::Modified
    );
    assert_eq!(
        player.orchestra_apply_status(&doc, seven, &high),
        Status::Applying
    );
    assert!(player.apply_orchestra(&doc, one, &low, &pass).is_err());
    player.finish_test_assignment(Ok(1));
    assert_eq!(
        player.orchestra_apply_status(&doc, seven, &high),
        Status::Loaded
    );
    assert!(player.out_of_date(None));
    player.apply_orchestra(&doc, one, &low, &pass).unwrap();
    player.finish_test_assignment(Err("refused low"));
    assert!(matches!(
        player.orchestra_apply_status(&doc, one, &low),
        Status::Failed(_)
    ));
    assert_eq!(
        player.orchestra_apply_status(&doc, seven, &high),
        Status::Loaded
    );
    player.apply_orchestra(&doc, one, &low, &pass).unwrap();
    player.finish_test_assignment(Ok(2));
    assert!(!player.out_of_date(None));

    let queue = player.server.as_ref().unwrap().schedule.as_ref().unwrap();
    let low_state = OrchestraState {
        revision: 3,
        active: true,
        owner_request: 0,
        sounding_request: 2,
        last_rollback: None,
    };
    let restored = OrchestraState {
        sounding_request: 0,
        last_rollback: Some(OrchestraRollback {
            target: 7,
            request: 1,
            frame: 1024,
        }),
        ..low_state
    };
    assert!(
        queue
            .poll_test_voices(&[(1, low_state)], &player.log)
            .is_err()
    );
    assert!(
        queue
            .poll_test_voices(&[(1, restored), (7, low_state)], &player.log)
            .is_err()
    );
    queue
        .poll_test_voices(&[(1, low_state), (7, restored)], &player.log)
        .unwrap();
    assert!(queue.take_notice());
    queue
        .poll_test_voices(&[(1, low_state), (7, restored)], &player.log)
        .unwrap();
    assert!(!queue.take_notice());
    assert_eq!(
        player.orchestra_apply_status(&doc, one, &low),
        Status::Loaded
    );
    assert!(matches!(
        player.orchestra_apply_status(&doc, seven, &high),
        Status::Failed(_)
    ));
    assert!(player.out_of_date(None));
    let undo = doc.replay(&edit.inverse).unwrap();
    player.reconcile(Some((&doc, LiveEdit::Orchestra)));
    assert!(!player.out_of_date(None));
    doc.replay(&undo.inverse).unwrap();
    player.reconcile(Some((&doc, LiveEdit::Orchestra)));
    assert!(player.out_of_date(None));
    assert_eq!(
        player.orchestra_apply_status(&doc, one, &low),
        Status::Loaded
    );
}

#[test]
fn undoing_a_body_last_settles_only_the_deferred_project_history() {
    for independent in [false, true] {
        let mut doc = reversed_pair();
        let (mut player, _performer) = admitted(&doc);
        player.compiled = Some(Compiled::stand_in(doc.document_id(), &doc.history_state()));
        let target = doc.instrument_targets().remove(0);
        let body = target.text.unwrap().replace("p4", "p4 + 55");
        let edit = commit_body(&mut player, &mut doc, &target.id, &body);
        let patch = doc.mixer_patch(MixerEdit::SetPanningEnabled { enabled: true });
        let mixer = doc.submit(ProjectOperation::Mixer(patch)).unwrap().unwrap();
        player.reconcile(Some((&doc, mixer.inverse.live_edit().unwrap())));
        assert!(player.compiled_waits());
        let undo = doc.replay(&mixer.inverse).unwrap();
        player.reconcile(Some((&doc, undo.inverse.live_edit().unwrap())));
        assert!(player.compiled_waits());
        if independent {
            player.note_deferred();
        }
        doc.replay(&edit.inverse).unwrap();
        player.reconcile(Some((&doc, LiveEdit::Orchestra)));
        assert!(!player.shared_body_waiting());
        assert_eq!(player.compiled_waits(), independent);
        assert_eq!(player.out_of_date(None), independent);
    }
}

fn withdraw_seventh(
    player: &mut Player,
    doc: &mut ProjectDocument,
    remove: bool,
) -> blue_data::project::ProjectChange {
    use blue_data::project::ArrangementEdit;
    let target = doc.instrument_targets().remove(1).id;
    let action = if remove {
        ArrangementEdit::Remove { target }
    } else {
        ArrangementEdit::SetEnabled {
            target,
            enabled: false,
        }
    };
    let change = doc
        .submit(ProjectOperation::Arrangement(doc.arrangement_patch(action)))
        .unwrap()
        .unwrap();
    dispatch_owner(player, doc, &change);
    change
}

fn dispatch_owner(
    player: &mut Player,
    doc: &ProjectDocument,
    change: &blue_data::project::ProjectChange,
) {
    let kind = change.inverse.live_edit().unwrap();
    assert_eq!(kind, LiveEdit::Compiled);
    assert!(
        player
            .reconcile(Some((doc, kind)))
            .unwrap()
            .contains("sent to the running pass")
    );
    assert_eq!(player.clips_status().unwrap().revision, doc.revision());
    assert!(player.out_of_date(None));
    assert!(player.orchestra_apply_busy());
}

#[test]
fn shared_retirement_and_history_preserve_the_confirmed_body_and_independent_waits() {
    use blue_host::engine::OrchestraState;
    for remove in [true, false] {
        let mut doc = reversed_pair();
        let (mut player, _performer) = admitted(&doc);
        player.compiled = Some(Compiled::stand_in(doc.document_id(), &doc.history_state()));
        let queue = player.server.as_ref().unwrap().schedule.clone().unwrap();
        let target = doc.instrument_targets().remove(1);
        let id = target.id;
        let body = target.text.unwrap().replace("p4", "p4 + 55");
        let pass = player.orchestra_apply_run().unwrap();
        commit_body(&mut player, &mut doc, &id, &body);
        player.apply_orchestra(&doc, &id, &body, &pass).unwrap();
        player.finish_test_assignment(Ok(1));

        let change = withdraw_seventh(&mut player, &mut doc, remove);
        queue.pop_test_owner(7, false)(Ok(Some(2)), 1, &player.log);
        let first = OrchestraState {
            revision: 2,
            active: true,
            owner_request: 0,
            sounding_request: 0,
            last_rollback: None,
        };
        let seventh = OrchestraState {
            active: false,
            owner_request: 2,
            sounding_request: 1,
            ..first
        };
        queue
            .poll_test_voices(&[(1, first), (7, seventh)], &player.log)
            .unwrap();
        assert!(!player.out_of_date(None));
        let undo = doc.replay(&change.inverse).unwrap();
        dispatch_owner(&mut player, &doc, &undo);
        queue.pop_test_owner(7, true)(Ok(Some(3)), 1, &player.log);
        assert_eq!(
            player.orchestra_apply_status(&doc, &id, &body),
            Status::Loaded
        );
        assert!(!player.out_of_date(None));
        let redo = doc.replay(&undo.inverse).unwrap();
        dispatch_owner(&mut player, &doc, &redo);
        player.mark_waiting();
        queue.pop_test_owner(7, false)(Ok(Some(4)), 1, &player.log);
        assert!(player.out_of_date(None));
        assert!(!player.shared_body_waiting());
    }
}

#[test]
fn undo_supersedes_a_shared_withdrawal_even_if_its_receipt_lands_late() {
    use blue_host::engine::DeliveryError;
    for adopted in [false, true] {
        let mut doc = reversed_pair();
        let (mut player, _performer) = admitted(&doc);
        let queue = player.server.as_ref().unwrap().schedule.clone().unwrap();
        let change = withdraw_seventh(&mut player, &mut doc, true);
        let retire = queue.pop_test_owner(7, false);
        let undo = doc.replay(&change.inverse).unwrap();
        dispatch_owner(&mut player, &doc, &undo);
        let target = doc.instrument_targets().remove(1);
        assert_eq!(
            player.orchestra_apply_status(&doc, &target.id, target.text.as_deref().unwrap()),
            Status::Unavailable
        );
        retire(
            if adopted {
                Ok(Some(1))
            } else {
                Err(DeliveryError::Fenced)
            },
            0,
            &player.log,
        );
        assert!(player.orchestra_apply_busy());
        assert!(player.out_of_date(None));
        queue.pop_test_owner(7, true)(Ok(adopted.then_some(2)), 0, &player.log);
        assert!(!player.out_of_date(None));
        let redo = doc.replay(&undo.inverse).unwrap();
        dispatch_owner(&mut player, &doc, &redo);
        queue.pop_test_owner(7, false)(Err(DeliveryError::Unsupported), 0, &player.log);
        assert!(player.out_of_date(None));
        assert!(!player.orchestra_apply_busy());
        assert!(queue.take_notice());
    }
}

#[test]
fn queued_owner_undo_never_publishes_the_body_it_fenced() {
    let mut doc = reversed_pair();
    let (mut player, _performer) = admitted(&doc);
    let queue = player.server.as_ref().unwrap().schedule.clone().unwrap();
    let pass = player.orchestra_apply_run().unwrap();
    let target = doc.instrument_targets().remove(1);
    let body = target.text.unwrap().replace("p4", "p4 + 77");
    commit_body(&mut player, &mut doc, &target.id, &body);
    player
        .apply_orchestra(&doc, &target.id, &body, &pass)
        .unwrap();
    let change = withdraw_seventh(&mut player, &mut doc, false);
    assert_eq!(player.test_pending_edits(), 1);
    let undo = doc.replay(&change.inverse).unwrap();
    dispatch_owner(&mut player, &doc, &undo);
    assert_eq!(player.test_pending_edits(), 1);
    queue.pop_test_owner(7, true)(Ok(None), 0, &player.log);
    assert_eq!(player.test_pending_edits(), 0);
    assert!(player.out_of_date(None));
    assert_eq!(
        player.orchestra_apply_status(&doc, &target.id, &body),
        Status::Modified
    );
    player
        .apply_orchestra(&doc, &target.id, &body, &pass)
        .unwrap();
    player.finish_test_assignment(Ok(1));
    assert!(!player.out_of_date(None));
}

fn interrupt_owner(
    player: &mut Player,
    doc: &mut ProjectDocument,
    number: &str,
) -> blue_data::project::ProjectChange {
    let edit = blue_data::project::ArrangementEdit::AddAt { id: number.into() };
    let change = doc
        .submit(ProjectOperation::Arrangement(doc.arrangement_patch(edit)))
        .unwrap()
        .unwrap();
    player.reconcile(Some((doc, change.inverse.live_edit().unwrap())));
    assert_eq!(player.test_pending_edits(), 0);
    assert!(player.shared_body_waiting());
    change
}

#[test]
fn queued_shared_owner_resumes_only_on_undo_of_the_incompatible_assignment() {
    for (restore, remove) in [(false, false), (true, false), (false, true)] {
        let mut doc = reversed_pair();
        let (mut player, _performer) = admitted(&doc);
        player.compiled = Some(Compiled::stand_in(doc.document_id(), &doc.history_state()));
        let queue = player.server.as_ref().unwrap().schedule.clone().unwrap();
        let off = withdraw_seventh(&mut player, &mut doc, remove);
        if restore {
            queue.pop_test_owner(7, false)(Ok(Some(1)), 0, &player.log);
            let on = doc.replay(&off.inverse).unwrap();
            dispatch_owner(&mut player, &doc, &on);
        }
        // Reusing 7 cannot acquire the deleted assignment's private voice.
        let extra = interrupt_owner(&mut player, &mut doc, if remove { "7" } else { "2" });
        let undo = doc.replay(&extra.inverse).unwrap();
        dispatch_owner(&mut player, &doc, &undo);
        assert_eq!(player.test_pending_edits(), 1);
        queue.pop_test_owner(7, restore)(Ok(Some(2)), 0, &player.log);
        assert!(!player.shared_body_waiting());
        if restore {
            assert!(!player.out_of_date(None));
        }
    }
}

#[test]
fn late_shared_owner_receipts_distinguish_fencing_from_a_definitive_refusal() {
    use blue_host::engine::DeliveryError;
    for restore in [false, true] {
        for result in [
            Ok(Some(2)),
            Err(DeliveryError::Fenced),
            Err(DeliveryError::Unsupported),
        ] {
            let mut doc = reversed_pair();
            let (mut player, _performer) = admitted(&doc);
            let queue = player.server.as_ref().unwrap().schedule.clone().unwrap();
            let off = withdraw_seventh(&mut player, &mut doc, false);
            if restore {
                queue.pop_test_owner(7, false)(Ok(Some(1)), 0, &player.log);
                let on = doc.replay(&off.inverse).unwrap();
                dispatch_owner(&mut player, &doc, &on);
            }
            let late = queue.pop_test_owner(7, restore);
            // A second interruption of the queued retry must retain the
            // original in-flight token until its result arrives.
            for _ in 0..2 {
                let extra = interrupt_owner(&mut player, &mut doc, "2");
                let undo = doc.replay(&extra.inverse).unwrap();
                dispatch_owner(&mut player, &doc, &undo);
            }
            let refused = matches!(result, Err(DeliveryError::Unsupported));
            let applied = result.is_ok();
            late(result, 0, &player.log);
            if refused {
                assert!(queue.take_notice());
                assert_eq!(player.test_pending_edits(), 0);
                assert!(player.shared_body_waiting());
                let extra = interrupt_owner(&mut player, &mut doc, "2");
                let undo = doc.replay(&extra.inverse).unwrap();
                player.reconcile(Some((&doc, undo.inverse.live_edit().unwrap())));
                assert_eq!(player.test_pending_edits(), 0);
                assert!(player.shared_body_waiting());
            } else {
                assert_eq!(player.test_pending_edits(), 1);
                queue.pop_test_owner(7, restore)(Ok((!applied).then_some(3)), 0, &player.log);
                assert!(!player.shared_body_waiting());
            }
        }
    }
}
