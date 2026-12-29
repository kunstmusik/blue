//! A moved processor depends on its successor and becomes the pasted group's successor.
mod independent;
mod superseded;
use super::*;
use blue_data::project::MixerEntryTransfer;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Outcome {
    GapBeforeStored,
    StoredBefore,
    StoredAfter,
    MissingMove,
    DisabledAnchor,
    DisabledMover,
    DisabledGroup,
    StopAfterAnchor,
    StopAfterMove,
    PassRetired,
    Supersede,
    StaleMove,
    MissingAnchorReceipt,
    RetainedMoveReceipt,
    RefuseAnchor,
    RefuseMove,
    RefuseGroup,
    Applied,
}

#[test]
fn a_qualified_final_image_cannot_substitute_for_the_missing_move() {
    exercise(Outcome::MissingMove);
}

#[test]
fn removing_the_unavailable_successor_releases_the_move_before_the_whole_group() {
    exercise(Outcome::Applied);
}

#[test]
fn a_declined_dependency_or_group_is_not_retried_by_a_send_edit() {
    for outcome in [Outcome::RefuseMove, Outcome::RefuseGroup] {
        exercise(outcome);
    }
}

#[test]
fn a_stage_without_an_installed_processor_cannot_authorize_a_partial_group() {
    exercise(Outcome::DisabledMover);
    exercise(Outcome::DisabledGroup);
}

#[test]
fn stopping_superseding_or_losing_the_first_receipt_bars_the_second_write() {
    exercise(Outcome::StopAfterMove);
    exercise(Outcome::PassRetired);
    exercise(Outcome::Supersede);
    exercise(Outcome::StaleMove);
}

fn perform(history: &mut ProjectHistory, action: MixerEdit) {
    let patch = history.document().mixer_patch(action);
    history
        .perform(ProjectOperation::Mixer(patch), "Mixer edit", &[], None)
        .unwrap()
        .unwrap();
}

fn stored(history: &mut ProjectHistory, live: &mut Live) -> bool {
    let patch = history
        .document()
        .scratch_pad_patch(blue_data::project::ScratchPadEdit {
            text: Some("Idea".into()),
            ..Default::default()
        });
    history
        .perform(
            ProjectOperation::ScratchPad(patch),
            "Scratch Pad",
            &[],
            None,
        )
        .unwrap()
        .unwrap();
    let kind = history.live_change(false).unwrap();
    assert_eq!(kind, LiveEdit::Stored);
    live.commit(history.document(), kind)
}

#[test]
fn stored_text_before_the_sequence_is_safe_and_superseding_a_waiting_group_is_visible() {
    exercise(Outcome::GapBeforeStored);
    exercise(Outcome::StoredBefore);
    exercise(Outcome::StoredAfter);
}

#[test]
fn correcting_the_uninstalled_successor_releases_three_distinct_revisions() {
    sequence(Outcome::Applied, true);
    sequence(Outcome::StoredBefore, true);
}

#[test]
fn a_correction_needs_the_complete_history_and_three_audible_changes() {
    for outcome in [
        Outcome::MissingMove,
        Outcome::GapBeforeStored,
        Outcome::DisabledAnchor,
        Outcome::DisabledMover,
        Outcome::DisabledGroup,
    ] {
        sequence(outcome, true);
    }
}

#[test]
fn a_missing_or_incomplete_receipt_cannot_authorize_the_next_stage() {
    sequence(Outcome::MissingAnchorReceipt, true);
    sequence(Outcome::RetainedMoveReceipt, true);
}

#[test]
fn a_correction_cannot_retry_a_declined_stage_or_release_interrupted_work() {
    for outcome in [
        Outcome::RefuseAnchor,
        Outcome::RefuseMove,
        Outcome::RefuseGroup,
        Outcome::StopAfterAnchor,
        Outcome::StopAfterMove,
        Outcome::StaleMove,
        Outcome::Supersede,
        Outcome::PassRetired,
        Outcome::StoredAfter,
    ] {
        sequence(outcome, true);
    }
}

fn exercise(outcome: Outcome) {
    sequence(outcome, false);
}

fn drain_fenced(queue: &Queue, staged: bool) {
    while let Some(edit) = {
        let mut state = queue.lock();
        state.pending.pop_front()
    } {
        let Pending::Routing(update) = edit else {
            panic!("unexpected control write")
        };
        assert_eq!(update.dependency.is_some(), staged);
        queue
            .deliver_routing_with(update, &Log::default(), |_, _| {
                panic!("published an unconfirmed dependency")
            })
            .unwrap();
    }
}

fn sequence(outcome: Outcome, correction: bool) {
    let mut doc = saved(true);
    let [source, room, master] = doc.mixer_snapshot().channels.try_into().unwrap();
    let definition = |name: &str, code: &str| {
        vec![EffectEdit::Definition {
            name: name.into(),
            inputs: 2,
            outputs: 2,
            modern: true,
            code: code.into(),
            comments: String::new(),
        }]
    };
    edit(
        &mut doc,
        MixerEdit::AddEffect {
            channel: room.id,
            tap: MixerTap::Pre,
            edits: definition("Side trim", "aout1 = ain1 * 0.25\naout2 = ain2 * 0.5"),
        },
    );
    let last = master.post[0].id.clone();
    edit(
        &mut doc,
        MixerEdit::EditEffect {
            target: last.clone(),
            edits: definition("Delay", "aout1 delay ain1, .005\naout2 delay ain2, .005"),
        },
    );
    let a = source.post[0].id.clone();
    let send = source.post[1].id.clone();
    let c = doc.mixer_snapshot().channels[1].pre[0].id.clone();
    // A blank project effect is valid to save, but has no ordered processor.
    let mut copy = doc.clone();
    edit(
        &mut copy,
        MixerEdit::AddEffect {
            channel: source.id.clone(),
            tap: MixerTap::Pre,
            edits: vec![],
        },
    );
    let blank = copy.mixer_snapshot().channels[0].pre[0].id.clone();
    if outcome == Outcome::DisabledAnchor {
        edit(
            &mut copy,
            MixerEdit::SetEntryEnabled {
                target: blank.clone(),
                enabled: false,
            },
        );
    }
    let unavailable = copy.copy_effect(&blank).unwrap();
    if outcome == Outcome::DisabledMover {
        edit(
            &mut doc,
            MixerEdit::SetEntryEnabled {
                target: c.clone(),
                enabled: false,
            },
        );
    }
    if outcome == Outcome::DisabledGroup {
        for key in [&last, &a] {
            edit(
                &mut copy,
                MixerEdit::SetEntryEnabled {
                    target: key.clone(),
                    enabled: false,
                },
            );
        }
    }
    let group = [&last, &a].map(|key| MixerEntryTransfer::Effect {
        effect: copy.copy_effect(key).unwrap(),
    });

    let plan = Arc::new(doc.to_realtime_engine_plan().unwrap());
    let startup = MixerStartup::prepare(&doc, &plan).unwrap();
    let MixerStartup::Routing(layout, None, state) = &startup else {
        panic!("expected ordered Score admission")
    };
    let mut live = Live::new(plan, state.as_ref().clone());
    let queue = live.queue();
    queue.activate_mixer(&startup);
    let mut history = ProjectHistory::new(doc);
    if outcome == Outcome::DisabledMover {
        commit(&mut history, &mut live, MixerEdit::AddSubchannel {});
        dispatch(&queue, false);
        let mut state = queue.lock();
        let targets = state.gate_owners.as_ref().unwrap().controls().to_vec();
        state.dynamic_lanes.refresh(false, true, targets);
        state.dynamic_lanes.topology_pending = false;
        state.dynamic_pending = false;
        assert_eq!(history.document().mixer_snapshot().channels.len(), 4);
    }
    let original = queue.lock().audible_graph.clone().unwrap();
    let owners = queue.lock().gate_owners.clone().unwrap();
    assert_eq!(layout.send_token(&send), Some(original.sends[0].token));
    let home = [(a.clone(), 1, 0), (c.clone(), 2, 0), (last.clone(), 5, 0)];
    if outcome == Outcome::DisabledMover {
        assert_eq!(owners.cold_placements(), home);
        assert!(
            !queue
                .lock()
                .audible_rack
                .as_ref()
                .unwrap()
                .processors
                .iter()
                .any(|p| p.key == c)
        );
    } else {
        confirmed(&queue, &home);
    }
    if outcome == Outcome::GapBeforeStored {
        perform(
            &mut history,
            MixerEdit::SetEntryEnabled {
                target: last.clone(),
                enabled: false,
            },
        );
    }
    if matches!(outcome, Outcome::StoredBefore | Outcome::GapBeforeStored) {
        assert!(!stored(&mut history, &mut live));
    }
    // Simulate a worker completing the correction before the next UI poll.
    // Keep the first warning visible and the final pasted group unpolled.
    let unpolled = correction && outcome == Outcome::Applied;
    let mut player = crate::engine::Player::default();
    let mut waiting = |history: &ProjectHistory, live: &mut Live| {
        assert!(
            history
                .document()
                .live_mixer_routing_update(layout)
                .is_err()
        );
        assert!(live.commit(history.document(), history.live_change(false).unwrap()));
        if !unpolled || history.position().cursor < 3 {
            let notice = queue.take_delivery().unwrap();
            assert!(notice.contains("next Play"));
            player.publish_delivery(notice);
        } else {
            assert!(matches!(
                queue.lock().notice,
                Some(crate::engine::live::DeliveryNotice::MixerWaiting(_))
            ));
        }
        assert!(queue.lock().pending.is_empty());
        assert_eq!(queue.lock().audible_graph.as_ref(), Some(&original));
        if outcome != Outcome::DisabledMover {
            confirmed(&queue, &home);
        }
    };
    perform(
        &mut history,
        MixerEdit::PasteEffect {
            channel: source.id.clone(),
            tap: MixerTap::Post,
            after: Some(a.clone()),
            effect: unavailable,
        },
    );
    waiting(&history, &mut live);
    let insertion = history.document().revision();
    let x = history.document().mixer_snapshot().channels[0].post[1]
        .id
        .clone();
    perform(
        &mut history,
        MixerEdit::MoveEntryTo {
            target: c.clone(),
            channel: source.id.clone(),
            tap: MixerTap::Post,
            index: 1,
        },
    );
    let movement = history.document().revision();
    // Losing the move observation leaves exactly the same final authored graph.
    if outcome != Outcome::MissingMove {
        waiting(&history, &mut live);
    }
    perform(
        &mut history,
        MixerEdit::PasteChainEntries {
            channel: source.id,
            tap: MixerTap::Post,
            after: Some(a.clone()),
            entries: group.into(),
        },
    );
    waiting(&history, &mut live);
    let authored = history.document().mixer_snapshot();
    assert!(authored.channels[1].pre.is_empty());
    let [first, r, t, mover, anchor, successor] = authored.channels[0].post.as_slice() else {
        panic!("expected A R T C X S")
    };
    assert_eq!(
        (&first.id, &mover.id, &anchor.id, &successor.id),
        (&a, &c, &x, &send)
    );
    assert_ne!(r.id, last);
    assert_ne!(t.id, a);
    let mut moved = vec![(a.clone(), 1, 0), (c.clone(), 1, 0), (last.clone(), 5, 0)];
    let mut pasted = vec![
        (a, 1, 0),
        (r.id.clone(), 1, 0),
        (t.id.clone(), 1, 0),
        (c, 1, 0),
        (last, 5, 0),
    ];

    let mut inserted = home.to_vec();
    let mut revisions = vec![movement];
    if correction {
        let placement = (x.clone(), 1, 0);
        inserted.insert(1, placement.clone());
        moved.insert(2, placement.clone());
        pasted.insert(4, placement);
        revisions.insert(0, insertion);
        perform(
            &mut history,
            MixerEdit::EditEffect {
                target: x,
                edits: definition(
                    "Corrected trim",
                    "aout1 = ain1 * 0.75\naout2 = ain2 * 0.625",
                ),
            },
        );
        let kind = history.live_change(false).unwrap();
        assert_eq!(kind, LiveEdit::Compiled);
        let deferred = live.commit(history.document(), kind);
        if matches!(
            outcome,
            Outcome::DisabledAnchor
                | Outcome::DisabledMover
                | Outcome::DisabledGroup
                | Outcome::MissingMove
                | Outcome::GapBeforeStored
        ) {
            assert!(deferred);
            assert!(queue.take_notice().unwrap().contains("next Play"));
            // Without proof the ordinary compiled edit may have queued
            // a fenced graph. It cannot claim the correction exemption.
            if matches!(outcome, Outcome::MissingMove | Outcome::GapBeforeStored) {
                drain_fenced(&queue, false);
            }
            let state = queue.lock();
            assert!(state.pending.is_empty());
            assert!(Arc::ptr_eq(state.gate_owners.as_ref().unwrap(), &owners));
            assert_eq!(state.audible_graph.as_ref(), Some(&original));
            return;
        }
        assert!(!deferred);
        assert_eq!(queue.lock().pending.len(), 3);
    } else {
        commit(
            &mut history,
            &mut live,
            MixerEdit::RemoveEntry { target: x },
        );
    }
    let resolution = history.document().revision();
    revisions.push(resolution);
    let proposal = history
        .document()
        .live_mixer_routing_update(layout)
        .unwrap();
    let mut authored_rows = pasted.clone();
    if outcome == Outcome::DisabledMover {
        authored_rows[4].1 = 7;
    }
    assert_eq!(proposal.cold_placements(), authored_rows);
    if matches!(
        outcome,
        Outcome::DisabledMover | Outcome::DisabledGroup | Outcome::GapBeforeStored
    ) {
        drain_fenced(&queue, false);
        assert!(queue.take_notice().is_some());
        assert_eq!(
            queue.lock().gate_owners.as_ref().unwrap().cold_placements(),
            home
        );
        assert_eq!(queue.lock().audible_graph.as_ref(), Some(&original));
        return;
    }
    let mut heard = home.to_vec();
    let shared_delivery_log = &player.log;
    if unpolled {
        assert!(shared_delivery_log.lock().unwrap().has_mixer_warning());
    }
    let mut attempts = Vec::new();
    for &revision in &revisions {
        let Some(Pending::Routing(update)) = queue.lock().pending.pop_front() else {
            break;
        };
        let before = queue.lock().gate_owners.clone().unwrap();
        assert_eq!(before.cold_placements(), heard.as_slice());
        let delivered =
            queue.deliver_routing_with(update, shared_delivery_log, |mut candidate, desired| {
                let rev = candidate.revision();
                assert_eq!(desired.load(Ordering::Acquire), rev);
                let next = candidate.resolve_dynamic(&before, 256, 1024).unwrap();
                assert_eq!(rev, revision);
                let (expected, refusal) = if rev == insertion {
                    (inserted.as_slice(), Outcome::RefuseAnchor)
                } else if rev == movement {
                    (moved.as_slice(), Outcome::RefuseMove)
                } else {
                    (pasted.as_slice(), Outcome::RefuseGroup)
                };
                assert_eq!(next.cold_placements(), expected);
                assert!(!candidate.gates_only() && !candidate.retain_effect());
                assert_eq!(next.controls(), owners.controls());
                assert_eq!(candidate.graph().sends, original.sends);
                attempts.push(rev);
                if outcome == refusal {
                    return Err(DeliveryError::Rejected("declined stage".into()));
                }
                if outcome == Outcome::MissingAnchorReceipt && revision == insertion {
                    return Ok(None);
                }
                if outcome == Outcome::RetainedMoveReceipt && revision == movement {
                    let mut receipt = gain_receipt(rev, attempts.len() as u64)?.unwrap();
                    receipt.retained_rack = true;
                    return Ok(Some(receipt));
                }
                if outcome == Outcome::StaleMove && revision == movement {
                    desired.store(0, Ordering::Release);
                }
                expected.clone_into(&mut heard);
                gain_receipt(rev, attempts.len() as u64)
            });
        if outcome == Outcome::MissingAnchorReceipt && revision == insertion
            || outcome == Outcome::RetainedMoveReceipt && revision == movement
        {
            assert!(matches!(delivered, Err(DeliveryError::Unresolved(_))));
            confirmed(&queue, &heard);
            drain_fenced(&queue, true);
            return;
        }
        delivered.unwrap();
        confirmed(&queue, &heard);
        if outcome == Outcome::StopAfterAnchor && revision == insertion
            || revision == movement
                && matches!(
                    outcome,
                    Outcome::StoredAfter
                        | Outcome::PassRetired
                        | Outcome::StopAfterMove
                        | Outcome::Supersede
                        | Outcome::StaleMove
                )
        {
            if matches!(outcome, Outcome::StopAfterMove | Outcome::StopAfterAnchor) {
                drop(live);
            } else if outcome == Outcome::PassRetired {
                queue.finish_pass().unwrap();
            } else if outcome == Outcome::StoredAfter {
                assert!(stored(&mut history, &mut live));
                assert!(queue.take_notice().unwrap().contains("next Play"));
            } else if outcome == Outcome::Supersede {
                history.travel(false).unwrap().unwrap();
                assert!(live.commit(history.document(), history.live_change(true).unwrap()));
            }
            let remaining = revisions.len() - attempts.len();
            for _ in 0..remaining {
                let Some(Pending::Routing(update)) = queue.lock().pending.pop_front() else {
                    panic!("no waiting stage")
                };
                queue
                    .deliver_routing_with(update, &Log::default(), |_, _| {
                        panic!("released an interrupted group")
                    })
                    .unwrap();
            }
            assert_eq!(attempts, revisions[..attempts.len()]);
            confirmed(
                &queue,
                if revision == insertion {
                    &inserted
                } else {
                    &moved
                },
            );
            return;
        }
    }
    assert!(queue.lock().pending.is_empty());

    assert_eq!(
        history.position().cursor,
        4 + usize::from(outcome == Outcome::StoredBefore)
    );
    assert_eq!(history.document().revision(), resolution);
    assert!(history.dirty());
    match outcome {
        Outcome::StoredAfter
        | Outcome::DisabledAnchor
        | Outcome::MissingAnchorReceipt
        | Outcome::RetainedMoveReceipt
        | Outcome::StopAfterAnchor
        | Outcome::GapBeforeStored
        | Outcome::DisabledMover
        | Outcome::DisabledGroup
        | Outcome::PassRetired
        | Outcome::StopAfterMove
        | Outcome::Supersede
        | Outcome::StaleMove => panic!("expected interrupted delivery"),
        Outcome::MissingMove => {
            assert!(attempts.is_empty());
            assert!(queue.take_notice().unwrap().contains("Restore"));
        }
        Outcome::StoredBefore | Outcome::Applied => {
            assert_eq!(attempts, revisions);
            assert_eq!(queue.take_notice(), None);
            if unpolled {
                let output = shared_delivery_log.lock().unwrap();
                assert!(!output.has_mixer_warning());
                assert!(output.shown().is_some_and(|line| {
                    line.starts_with(&format!("Live mixer revision {resolution} ·"))
                }));
            }
            confirmed(&queue, &pasted);
            return;
        }
        Outcome::RefuseAnchor | Outcome::RefuseMove | Outcome::RefuseGroup => {
            let end = if outcome == Outcome::RefuseAnchor {
                1
            } else if outcome == Outcome::RefuseMove {
                revisions.len() - 1
            } else {
                revisions.len()
            };
            assert_eq!(attempts, revisions[..end]);
            assert!(queue.take_notice().unwrap().contains("declined stage"));
        }
    }
    commit(
        &mut history,
        &mut live,
        MixerEdit::SetSendAmount {
            target: send,
            amount: 0.625,
        },
    );
    let Some(Pending::Routing(update)) = queue.lock().pending.pop_front() else {
        panic!("expected Send update")
    };
    queue
        .deliver_routing_with(update, &Log::default(), |_, _| {
            panic!("a sibling retried the refused placement")
        })
        .unwrap();
    assert!(queue.take_notice().is_some());
    confirmed(&queue, &heard);
    assert_eq!(queue.lock().audible_graph.as_ref(), Some(&original));
}
