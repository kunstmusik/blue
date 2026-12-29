//! C leaves the audible Pre chain without ever sounding in Post.
//! B moves only after the removal is settled and X is resolved.
use super::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Reply {
    Applied,
    MuteAfter,
    Early,
    BeforeBarrier,
    Refused,
    Stale,
    ReplacedOwners,
    Retired,
}

#[test]
fn removing_a_waiting_mover_releases_only_the_surviving_move_and_any_correction() {
    run(&[Reply::Applied], false);
    run(&[Reply::Applied], true);
}

#[test]
fn resolving_a_superseded_move_requires_the_exact_settled_removal() {
    for reply in [
        Reply::Early,
        Reply::BeforeBarrier,
        Reply::Refused,
        Reply::Stale,
        Reply::ReplacedOwners,
        Reply::Retired,
    ] {
        run(&[reply], false);
        run(&[reply], true);
    }
}

#[test]
fn settled_removal_history_projects_only_c_before_releasing_b() {
    use Reply::Applied;
    run(&[Applied; 3], true);
    run(&[Applied; 5], false);
}

#[test]
fn replay_cannot_borrow_an_unsettled_removal_or_restore_receipt() {
    use Reply::Applied;
    for failed in [
        Reply::Early,
        Reply::BeforeBarrier,
        Reply::Refused,
        Reply::Stale,
        Reply::ReplacedOwners,
        Reply::Retired,
    ] {
        run(&[failed, Applied, Applied], true);
        run(&[Applied, failed, Applied], true);
        run(&[Applied, Applied, failed], true);
    }
}

#[test]
fn mute_after_restoration_protects_the_heard_order_and_ends_replay() {
    run(&[Reply::MuteAfter], false);
    run(&[Reply::Applied, Reply::MuteAfter], false);
}

#[test]
fn correction_after_undo_waits_for_play_even_after_the_restoration_settles() {
    run(&[Reply::Applied; 2], true);
}

fn run(steps: &[Reply], correct: bool) {
    let mut doc = saved(true);
    let [source, room, master] = doc.mixer_snapshot().channels.try_into().unwrap();
    let trim = || {
        vec![EffectEdit::Definition {
            name: "Trim".into(),
            inputs: 2,
            outputs: 2,
            modern: true,
            code: "aout1 = ain1 * 0.75\naout2 = ain2 * 0.625".into(),
            comments: String::new(),
        }]
    };
    for tap in [
        MixerTap::Pre,
        MixerTap::Pre,
        MixerTap::Pre,
        MixerTap::Post,
        MixerTap::Post,
    ] {
        edit(
            &mut doc,
            MixerEdit::AddEffect {
                channel: room.id.clone(),
                tap,
                edits: trim(),
            },
        );
    }
    let strip = &doc.mixer_snapshot().channels[1];
    let [a, b, c] = [0, 1, 2].map(|i| strip.pre[i].id.clone());
    let [d, e] = [0, 1].map(|i| strip.post[i].id.clone());
    let mut donor = doc.clone();
    edit(
        &mut donor,
        MixerEdit::AddEffect {
            channel: source.id.clone(),
            tap: MixerTap::Pre,
            edits: vec![],
        },
    );
    let blank = donor
        .copy_effect(&donor.mixer_snapshot().channels[0].pre[0].id)
        .unwrap();

    let plan = Arc::new(doc.to_realtime_engine_plan().unwrap());
    let startup = MixerStartup::prepare(&doc, &plan).unwrap();
    let MixerStartup::Routing(_, None, state) = &startup else {
        panic!("expected ordered admission")
    };
    let mut live = Live::new(plan, state.as_ref().clone());
    let queue = live.queue();
    queue.activate_mixer(&startup);
    let mut history = ProjectHistory::new(doc);
    let commit = |history: &mut ProjectHistory, live: &mut Live, edit| {
        perform(history, edit);
        live.commit(history.document(), history.live_change(false).unwrap())
    };
    let first_slot = history.document().revision() + 1;
    for (index, action) in [
        MixerEdit::PasteEffect {
            channel: room.id.clone(),
            tap: MixerTap::Post,
            after: None,
            effect: blank,
        },
        MixerEdit::MoveEntryTo {
            target: c.clone(),
            channel: room.id.clone(),
            tap: MixerTap::Post,
            index: 2,
        },
        MixerEdit::MoveEntryTo {
            target: b.clone(),
            channel: room.id,
            tap: MixerTap::Post,
            index: 3,
        },
    ]
    .into_iter()
    .enumerate()
    {
        // Both event orders must preserve the failed engine operation
        // even if the UI has not polled since the previous edit.
        if index == 0 {
            queue.notify(blue_data::project::EFFECT_FAILED);
        }
        assert!(commit(&mut history, &mut live, action));
        if index == 1 {
            queue.notify(blue_data::project::EFFECT_FAILED);
        }
        let mut player = crate::engine::Player::default();
        queue.publish_notices(&mut player);
        player.refresh_messages();
        assert!(player.messages().contains("next Play"));
        assert!(player.log.lock().unwrap().has_mixer_warning());
        assert_eq!(player.new_notice, index < 2);
        assert_eq!(
            player
                .messages()
                .contains(blue_data::project::EFFECT_FAILED),
            index < 2
        );
        assert!(queue.lock().pending.is_empty());
    }
    let x = history.document().mixer_snapshot().channels[1].post[4]
        .id
        .clone();
    assert!(commit(
        &mut history,
        &mut live,
        MixerEdit::RemoveEntry { target: c.clone() }
    ));
    let mut sounding = vec![
        (source.post[0].id.clone(), 1, 0),
        (a, 2, 0),
        (b.clone(), 2, 0),
        (c.clone(), 2, 0),
        (d, 3, 0),
        (e, 3, 0),
        (master.post[0].id.clone(), 5, 0),
    ];
    confirmed(&queue, &sounding);
    let mut player = crate::engine::Player::default();
    let log = player.log.clone();
    for (offset, &reply) in steps.iter().enumerate() {
        let slot = first_slot + offset as u32;
        let restored = offset % 2 == 1;
        assert_eq!(history.position().cursor, if restored { 3 } else { 4 });
        assert_eq!(queue.lock().blocked_cold_inserts, Some(slot + 3));
        let Some(Pending::Routing(update)) = queue.lock().pending.pop_front() else {
            panic!("missing superseding removal")
        };
        assert!(queue.lock().pending.is_empty());
        let stage = update.dependency.clone().unwrap();
        let (label, notice) = if restored {
            (
                "Mixer effect restoration",
                crate::engine::live::mixer::RESTORATION_APPLIED,
            )
        } else {
            (
                "Mixer effect removal",
                crate::engine::live::mixer::REMOVAL_APPLIED,
            )
        };
        assert_eq!(stage.shifted, Some(label));
        let replay = offset + 1 < steps.len();
        let next = |history: &mut ProjectHistory, live: &mut Live| {
            if replay {
                history.travel(restored).unwrap().unwrap();
                return live.commit(history.document(), history.live_change(!restored).unwrap());
            }
            let action = if correct {
                MixerEdit::EditEffect {
                    target: x.clone(),
                    edits: trim(),
                }
            } else {
                MixerEdit::RemoveEntry { target: x.clone() }
            };
            commit(history, live, action)
        };
        if reply == Reply::Early {
            assert!(next(&mut history, &mut live));
        }
        if reply == Reply::Retired {
            queue.finish_pass().unwrap();
        }
        let mut called = false;
        queue
            .deliver_routing_with(update, &log, |candidate, desired| {
                called = true;
                assert_eq!(candidate.revision(), slot);
                match reply {
                    Reply::Refused => {
                        return Err(DeliveryError::Rejected("declined removal".into()));
                    }
                    Reply::Stale => desired.store(0, Ordering::Release),
                    _ => {}
                }
                gain_receipt(slot, offset as u64 + 1)
            })
            .unwrap();
        assert_eq!(called, !matches!(reply, Reply::Early | Reply::Retired));
        if reply == Reply::Retired {
            return;
        }
        if called && reply != Reply::Refused {
            if restored {
                sounding.insert(3, (c.clone(), 2, 0));
            } else {
                sounding.remove(3);
            }
        }
        confirmed(&queue, &sounding);
        if reply == Reply::BeforeBarrier {
            assert!(next(&mut history, &mut live));
        }
        {
            let mut state = queue.lock();
            let targets = state.gate_owners.as_ref().unwrap().controls().to_vec();
            state.dynamic_lanes.refresh(false, false, targets);
            state.dynamic_lanes.topology_pending = false;
            if reply == Reply::ReplacedOwners {
                let copy = state.gate_owners.as_ref().unwrap().as_ref().clone();
                state.gate_owners = Some(Arc::new(copy));
            }
            state.dynamic_pending = false;
            stage.announce(&mut state);
            assert_eq!(
                matches!(
                    &state.notice,
                    Some(crate::engine::live::DeliveryNotice::MixerWaiting(text))
                        if text == notice
                ),
                matches!(reply, Reply::Applied | Reply::MuteAfter)
            );
        }
        if reply == Reply::MuteAfter {
            commit(
                &mut history,
                &mut live,
                MixerEdit::SetChannelGates {
                    target: source.id,
                    muted: Some(true),
                    solo: None,
                },
            );
            assert!(!live.dependencies.requires_handoff());
            let Some(Pending::Routing(gate)) = queue.lock().pending.pop_front() else {
                panic!("missing protective mute")
            };
            assert!(gate.dependency.is_none());
            let current = queue.lock().gate_owners.clone().unwrap();
            let mut published = false;
            queue
                .deliver_routing_with(gate, &log, |mut candidate, _| {
                    published = true;
                    assert!(candidate.gates_only());
                    let next = candidate.resolve_dynamic(&current, 256, 1024).unwrap();
                    assert_eq!(next.cold_placements(), sounding);
                    assert_eq!(candidate.graph().sends[0].gate, 0.);
                    gain_receipt(candidate.revision(), offset as u64 + 2)
                })
                .unwrap();
            assert!(published);
            confirmed(&queue, &sounding);
            assert!(queue.lock().pending.is_empty());
            queue.publish_notices(&mut player);
            player.refresh_messages();
            assert!(player.messages().contains("next Play"));
            assert!(!player.messages().contains(notice));
            assert!(log.lock().unwrap().has_mixer_warning());
            assert!(!player.new_notice);
            return;
        }
        if reply == Reply::Applied && (replay || !restored) {
            queue.publish_notices(&mut player);
        }
        if !matches!(reply, Reply::Early | Reply::BeforeBarrier) {
            assert_eq!(
                next(&mut history, &mut live),
                replay || restored || reply != Reply::Applied
            );
        }
        if reply != Reply::Applied || (restored && !replay) {
            assert!(queue.lock().pending.is_empty(), "{reply:?}");
            confirmed(&queue, &sounding);
            queue.publish_notices(&mut player);
            player.refresh_messages();
            assert!(player.messages().contains("next Play"), "{reply:?}");
            assert!(log.lock().unwrap().has_mixer_warning(), "{reply:?}");
            assert_eq!(player.new_notice, reply == Reply::Refused, "{reply:?}");
            if reply == Reply::Refused {
                assert!(player.messages().contains("declined removal"));
            }
            return;
        }
    }
    let slot = first_slot + steps.len() as u32 - 1;
    assert_eq!(queue.take_notice(), None);
    assert_eq!(history.position().cursor, 5);
    assert_eq!(queue.lock().pending.len(), if correct { 2 } else { 1 });
    let deliver = |revision, label, expected: &[Placement]| {
        let Some(Pending::Routing(update)) = queue.lock().pending.pop_front() else {
            panic!("missing stage {revision}")
        };
        assert_eq!(update.dependency.as_ref().unwrap().shifted, label);
        queue
            .deliver_routing_with(update, &log, |candidate, _| {
                assert_eq!(candidate.revision(), revision);
                gain_receipt(revision, revision.into())
            })
            .unwrap();
        confirmed(&queue, expected);
    };
    assert!(log.lock().unwrap().has_mixer_warning());
    if correct {
        sounding.insert(5, (x, 3, 0));
        deliver(slot + 1, Some("Mixer correction"), &sounding);
        assert!(log.lock().unwrap().has_mixer_warning());
        assert_eq!(queue.lock().blocked_cold_inserts, Some(slot + 3));
    }
    sounding.remove(2);
    sounding.insert(4, (b, 3, 0));
    deliver(slot + 4, None, &sounding);
    assert!(!log.lock().unwrap().has_mixer_warning());
    assert!(queue.lock().pending.is_empty());
    assert_eq!(queue.lock().blocked_cold_inserts, None);
}
