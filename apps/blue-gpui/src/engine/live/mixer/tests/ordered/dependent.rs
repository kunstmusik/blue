//! A moved processor depends on its successor and becomes the pasted group's successor.
use super::*;
use blue_data::project::MixerEntryTransfer;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Outcome {
    GapBeforeStored,
    StoredBefore,
    StoredAfter,
    MissingMove,
    DisabledMover,
    DisabledGroup,
    StopAfterMove,
    PassRetired,
    Supersede,
    StaleMove,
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

fn exercise(outcome: Outcome) {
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
    let unavailable = copy
        .copy_effect(&copy.mixer_snapshot().channels[0].pre[0].id)
        .unwrap();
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
    let waiting = |history: &ProjectHistory, live: &mut Live| {
        assert!(
            history
                .document()
                .live_mixer_routing_update(layout)
                .is_err()
        );
        assert!(live.commit(history.document(), history.live_change(false).unwrap()));
        assert!(queue.take_notice().unwrap().contains("next Play"));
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
    let moved = [(a.clone(), 1, 0), (c.clone(), 1, 0), (last.clone(), 5, 0)];
    let pasted = [
        (a, 1, 0),
        (r.id.clone(), 1, 0),
        (t.id.clone(), 1, 0),
        (c, 1, 0),
        (last, 5, 0),
    ];

    commit(
        &mut history,
        &mut live,
        MixerEdit::RemoveEntry { target: x },
    );
    let removal = history.document().revision();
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
        while let Some(Pending::Routing(update)) = {
            let mut state = queue.lock();
            state.pending.pop_front()
        } {
            queue
                .deliver_routing_with(update, &Log::default(), |_, _| {
                    panic!("published a partial dependency")
                })
                .unwrap();
        }
        assert!(queue.take_notice().is_some());
        assert_eq!(
            queue.lock().gate_owners.as_ref().unwrap().cold_placements(),
            home
        );
        assert_eq!(queue.lock().audible_graph.as_ref(), Some(&original));
        return;
    }
    let mut heard = home.to_vec();
    let mut attempts = Vec::new();
    for _ in 0..2 {
        let Some(Pending::Routing(update)) = queue.lock().pending.pop_front() else {
            break;
        };
        let before = queue.lock().gate_owners.clone().unwrap();
        assert_eq!(before.cold_placements(), heard.as_slice());
        queue
            .deliver_routing_with(update, &Log::default(), |mut candidate, desired| {
                let rev = candidate.revision();
                assert_eq!(desired.load(Ordering::Acquire), rev);
                let next = candidate.resolve_dynamic(&before, 256, 1024).unwrap();
                let (expected, refusal) = match attempts.len() {
                    0 => (moved.as_slice(), Outcome::RefuseMove),
                    1 => (pasted.as_slice(), Outcome::RefuseGroup),
                    _ => panic!("unexpected retry"),
                };
                assert_eq!(next.cold_placements(), expected);
                assert!(!candidate.gates_only() && !candidate.retain_effect());
                assert_eq!(next.controls(), owners.controls());
                assert_eq!(candidate.graph().sends, original.sends);
                attempts.push(rev);
                if outcome == refusal {
                    return Err(DeliveryError::Rejected("declined stage".into()));
                }
                if outcome == Outcome::StaleMove {
                    desired.store(0, Ordering::Release);
                }
                expected.clone_into(&mut heard);
                gain_receipt(rev, attempts.len() as u64)
            })
            .unwrap();
        confirmed(&queue, &heard);
        if matches!(
            outcome,
            Outcome::StoredAfter
                | Outcome::PassRetired
                | Outcome::StopAfterMove
                | Outcome::Supersede
                | Outcome::StaleMove
        ) {
            if outcome == Outcome::StopAfterMove {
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
            let Some(Pending::Routing(second)) = queue.lock().pending.pop_front() else {
                panic!("no waiting stage")
            };
            queue
                .deliver_routing_with(second, &Log::default(), |_, _| {
                    panic!("released an interrupted group")
                })
                .unwrap();
            assert_eq!(attempts, [movement]);
            confirmed(&queue, &moved);
            return;
        }
    }
    assert!(queue.lock().pending.is_empty());

    assert_eq!(
        history.position().cursor,
        4 + usize::from(outcome == Outcome::StoredBefore)
    );
    assert_eq!(history.document().revision(), removal);
    assert!(history.dirty());
    match outcome {
        Outcome::StoredAfter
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
            assert_eq!(attempts, [movement, removal]);
            assert_eq!(queue.take_notice(), None);
            confirmed(&queue, &pasted);
            return;
        }
        Outcome::RefuseMove | Outcome::RefuseGroup => {
            if outcome == Outcome::RefuseMove {
                assert_eq!(attempts, [movement]);
            } else {
                assert_eq!(attempts, [movement, removal]);
            }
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
