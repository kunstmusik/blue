//! Commit real history through the shared queue. Only host responses are simulated.
use super::*;

fn start() -> Score {
    launch_routed(
        &crate::test_support::saved_shared_delay(&shared_xml(), true),
        true,
    )
}

fn remove(score: &mut Score) {
    let target = score.history.document().mixer_snapshot().channels[1].pre[0]
        .id
        .clone();
    compiled_edit(score, MixerEdit::RemoveEntry { target });
}

fn travel(score: &mut Score, redo: bool) {
    score.history.travel(redo).unwrap().unwrap();
    score.live.commit(
        score.history.document(),
        score.history.live_change(!redo).unwrap(),
    );
}

fn pop(queue: &Queue) -> RoutingUpdate {
    let Some(Pending::Routing(update)) = queue.lock().pending.pop_front() else {
        panic!("expected an ordered delay revision")
    };
    update
}

fn check(queue: &Queue, present: bool, restored: bool) {
    let state = queue.lock();
    let owners = state.gate_owners.as_ref().unwrap();
    assert_eq!(owners.warm_placement(), Some((2, 0)));
    assert_eq!(owners.saved_delay_present(), Some(present));
    if present {
        assert_eq!(owners.saved_delay_restored(), restored);
    }
    assert_eq!(
        state.audible_rack.as_ref().unwrap().processors.len(),
        usize::from(present)
    );
}

#[test]
fn queued_removal_and_undo_need_independent_delay_receipts() {
    let mut score = start();
    let queue = score.live.queue();
    let initial = score.history.document().mixer_snapshot().channels;
    remove(&mut score);
    let removal = pop(&queue);
    // The worker already owns the removal, but it has not answered.
    travel(&mut score, false);
    let undo = pop(&queue);
    assert!(queue.lock().pending.is_empty());
    assert!(!score.history.dirty());
    assert_eq!(score.history.document().mixer_snapshot().channels, initial);
    check(&queue, true, false);
    queue
        .deliver_routing_with(removal, &Log::default(), |c, _| {
            assert!(c.effect().processors.is_empty());
            gain_receipt(c.revision(), 1)
        })
        .unwrap();
    check(&queue, false, false);
    assert!(queue.lock().pending_inserts.upgrade().is_some());
    queue
        .deliver_routing_with(undo, &Log::default(), |c, _| {
            assert_eq!(c.effect().processors[0].key, initial[1].pre[0].id);
            gain_receipt(c.revision(), 2)
        })
        .unwrap();
    check(&queue, true, true);
    assert!(queue.lock().pending_inserts.upgrade().is_none());
}

#[test]
fn a_refused_delay_lifetime_cannot_ride_a_queued_send_amount() {
    for restore in [false, true] {
        for reply in ["rejected", "unchanged", "retained"] {
            let mut score = start();
            let queue = score.live.queue();
            remove(&mut score);
            if restore {
                score.route(false);
                travel(&mut score, false);
            }
            let request = pop(&queue);
            let send = score.history.document().mixer_snapshot().channels[0].post[0]
                .id
                .clone();
            compiled_edit(
                &mut score,
                MixerEdit::SetSendAmount {
                    target: send,
                    amount: 0.625,
                },
            );
            let later = pop(&queue);
            check(&queue, !restore, false);
            queue
                .deliver_routing_with(request, &Log::default(), |c, _| {
                    assert_eq!(c.effect().processors.is_empty(), !restore);
                    match reply {
                        "rejected" => Err(DeliveryError::Rejected("delay refused".into())),
                        "unchanged" => Ok(None),
                        _ => {
                            let mut applied = gain_receipt(c.revision(), 2)?.unwrap();
                            applied.retained_rack = true;
                            Ok(Some(applied))
                        }
                    }
                })
                .unwrap();
            assert!(queue.lock().cold_delivery_refusal.is_some());
            queue
                .deliver_routing_with(later, &Log::default(), |_, _| {
                    panic!("queued amount retried the refused delay edit")
                })
                .unwrap();
            check(&queue, !restore, false);
        }
    }
}

#[test]
fn removing_a_sibling_cannot_publish_a_refused_delay_removal() {
    let mut score = start();
    let queue = score.live.queue();
    let source = score.history.document().mixer_snapshot().channels[0]
        .id
        .clone();
    compiled_edit(
        &mut score,
        MixerEdit::AddEffect {
            channel: source,
            tap: MixerTap::Pre,
            edits: vec![],
        },
    );
    let sibling = score.history.document().mixer_snapshot().channels[0].pre[0]
        .id
        .clone();
    remove(&mut score);
    assert!(queue.lock().pending.is_empty());
    assert_eq!(
        queue.lock().blocked_cold_inserts,
        Some(score.history.document().revision())
    );
    compiled_edit(&mut score, MixerEdit::RemoveEntry { target: sibling });
    queue
        .deliver_routing_with(pop(&queue), &Log::default(), |_, _| {
            panic!("applied a refused retirement")
        })
        .unwrap();
    check(&queue, true, false);
    assert!(queue.lock().cold_delivery_refusal.is_some());
    // Undo sibling removal, refused retirement, then sibling insertion.
    for _ in 0..3 {
        travel(&mut score, false);
    }
    score.route(false);
    assert!(queue.lock().cold_delivery_refusal.is_none());
    check(&queue, true, false);
    remove(&mut score);
    score.route(false);
    check(&queue, false, false);
}

#[test]
fn capacity_refusal_leaves_the_authored_delay_pending_and_the_compiled_fader_live() {
    let mut score = start();
    let queue = score.live.queue();
    let initial = score.history.document().mixer_snapshot().channels;
    remove(&mut score);
    score.route(false);
    travel(&mut score, false);
    let restore = pop(&queue);
    queue
        .deliver_routing_with(restore, &Log::default(), |candidate, _| {
            assert_eq!(candidate.effect().processors[0].key, initial[1].pre[0].id);
            Err(DeliveryError::Rejected("No processor capacity.".into()))
        })
        .unwrap();
    check(&queue, false, false);
    assert!(queue.lock().cold_delivery_refusal.is_some());
    assert!(!score.history.dirty());
    assert_eq!(score.history.document().mixer_snapshot().channels, initial);
    assert!(queue.lock().pending.is_empty());

    // The compiled Master fader still targets the last acknowledged mix.
    compiled_edit(
        &mut score,
        MixerEdit::SetChannelLevel {
            target: initial[2].id.clone(),
            level: -9.,
        },
    );
    let mut levels = Vec::new();
    score
        .worker
        .drain(&score.live.plan, &queue, |write| {
            let Write::Controls(values) = write else {
                panic!("Master trim retried the pending installation")
            };
            levels.extend(values);
            Ok(())
        })
        .unwrap();
    assert_eq!(levels, [(Master::new(&score).channel, -9.)]);
    check(&queue, false, false);
    assert!(score.history.dirty());

    // A switch can only close a gate on the existing, dry graph.
    compiled_edit(
        &mut score,
        MixerEdit::SetChannelGates {
            target: initial[0].id.clone(),
            muted: Some(true),
            solo: None,
        },
    );
    score.route(true);
    check(&queue, false, false);
    assert!(queue.lock().cold_delivery_refusal.is_some());
    assert_eq!(
        score.history.document().mixer_snapshot().channels[1].pre,
        initial[1].pre
    );

    // Restore confirmed absence deliberately. Only a new Undo can recreate the delay.
    remove(&mut score);
    score.route(false);
    check(&queue, false, false);
    assert!(queue.lock().cold_delivery_refusal.is_none());
    travel(&mut score, false);
    score.route(false);
    check(&queue, true, true);
    assert_eq!(
        score.history.document().mixer_snapshot().channels[1].pre,
        initial[1].pre
    );
    assert!(queue.lock().pending.is_empty());
}

#[test]
fn restored_delay_moves_only_after_confirmation_and_retires_again_at_home() {
    let mut score = start();
    let queue = score.live.queue();
    let initial = score.history.document().mixer_snapshot().channels;
    let controls = queue
        .lock()
        .gate_owners
        .as_ref()
        .unwrap()
        .controls()
        .to_vec();
    assert_eq!(controls.len(), 1);
    let target = initial[1].pre[0].id.clone();
    let verify = |site| {
        let state = queue.lock();
        let owners = state.gate_owners.as_ref().unwrap();
        assert_eq!(owners.warm_placement(), Some((site, 0)));
        assert_eq!(owners.saved_delay_present(), Some(true));
        assert!(owners.saved_delay_restored());
        assert_eq!(owners.controls(), controls);
        let [delay] = state.audible_rack.as_ref().unwrap().processors.as_slice() else {
            panic!("one confirmed delay")
        };
        assert_eq!(delay.key, target);
        assert!(delay.enabled);
    };
    remove(&mut score);
    score.route(false);
    check(&queue, false, false);
    travel(&mut score, false);
    score.route(false);
    verify(2);
    compiled_edit(
        &mut score,
        MixerEdit::MoveEntryTo {
            target: target.clone(),
            channel: initial[2].id.clone(),
            tap: MixerTap::Post,
            index: 0,
        },
    );
    assert_eq!(
        score.history.document().mixer_snapshot().channels[2].post[0].id,
        target
    );
    verify(2);
    score.route(false);
    verify(5);
    travel(&mut score, false);
    assert_eq!(score.history.document().mixer_snapshot().channels, initial);
    assert!(!score.history.dirty());
    verify(5);
    score.route(false);
    verify(2);
    remove(&mut score);
    score.route(false);
    check(&queue, false, false);
    travel(&mut score, false);
    score.route(false);
    verify(2);
    assert_eq!(score.history.document().mixer_snapshot().channels, initial);
    assert!(queue.lock().pending.is_empty());
}

#[test]
fn saved_strip_fader_waits_for_the_restored_audio_owner() {
    for (accept, pending_trim) in [(true, false), (true, true), (false, true)] {
        let mut score = start();
        let queue = score.live.queue();
        let initial = score.history.document().mixer_snapshot().channels;
        let owner = &initial[1].id;
        let original = queue.lock().audible_graph.clone().unwrap();
        let parameter = score
            .history
            .document()
            .mixer_control_parameter_id(owner, None)
            .unwrap()
            .to_owned();
        let channel = score
            .live
            .plan
            .controls
            .iter()
            .find(|c| &c.owner == owner && c.parameter_id == parameter)
            .unwrap()
            .channel
            .clone();
        compiled_edit(
            &mut score,
            MixerEdit::RemoveSubchannel {
                target: owner.clone(),
            },
        );
        let removal = pop(&queue);
        // The authored keys are back before either engine answer has arrived.
        travel(&mut score, false);
        let restoration = pop(&queue);
        assert_eq!(score.history.document().mixer_snapshot().channels, initial);
        assert!(!score.history.dirty());
        let trim = |score: &mut Score, level| {
            compiled_edit(
                score,
                MixerEdit::SetChannelLevel {
                    target: owner.clone(),
                    level,
                },
            )
        };
        if pending_trim {
            // The old audio owner is still present. The edit addresses its successor.
            trim(&mut score, -15.);
        }
        queue
            .deliver_routing_with(removal, &Log::default(), |c, _| {
                assert!(c.effect().processors.is_empty());
                gain_receipt(c.revision(), 1)
            })
            .unwrap();
        let removed = queue.lock().audible_graph.clone().unwrap();
        assert_eq!(removed.strips, [original.strips[0], original.strips[2]]);
        assert_eq!(removed.sends.len(), 1);
        assert_eq!(removed.chains[0..2], original.chains[0..2]);
        let mut corrected = original.sends[0];
        corrected.destination = removed.strips[1].slot;
        assert_eq!(removed.sends[0], corrected);
        assert!(
            queue
                .lock()
                .audible_rack
                .as_ref()
                .unwrap()
                .processors
                .is_empty()
        );
        queue
            .deliver_routing_with(restoration, &Log::default(), |c, _| {
                assert_eq!(c.effect().processors[0].key, initial[1].pre[0].id);
                if accept {
                    gain_receipt(c.revision(), 2)
                } else {
                    Err(DeliveryError::Rejected("Strip not ready".into()))
                }
            })
            .unwrap();
        if accept {
            let state = queue.lock();
            let fresh = state.audible_graph.as_ref().unwrap();
            assert_eq!(fresh.strips.len(), 3);
            assert_eq!(fresh.chains[0..2], original.chains[0..2]);
            assert_eq!(fresh.sends.len(), 1);
            let mut restored = original.sends[0];
            restored.destination = fresh.strips[1].slot;
            assert_eq!(fresh.sends[0], restored);
            assert_eq!(fresh.strips[0], original.strips[0]);
            assert_eq!(fresh.strips[2], original.strips[2]);
            assert_ne!(
                (fresh.strips[1].slot, fresh.strips[1].incarnation),
                (original.strips[1].slot, original.strips[1].incarnation)
            );
        } else {
            assert_eq!(queue.lock().audible_graph.as_ref(), Some(&removed));
            assert!(queue.lock().pending.is_empty());
        }
        if accept && pending_trim {
            compiled_edit(
                &mut score,
                MixerEdit::SetChannelLevel {
                    target: initial[2].id.clone(),
                    level: -8.,
                },
            );
            let mut delivered = Vec::new();
            score
                .worker
                .drain(&score.live.plan, &queue, |write| {
                    let Write::Controls(values) = write else {
                        panic!("Master must not retry a strip change")
                    };
                    delivered.extend(values);
                    Ok(())
                })
                .unwrap();
            assert_eq!(delivered.len(), 1);
            assert_ne!(delivered[0].0, channel);
            assert_eq!(delivered[0].1, -8.);
        }
        trim(&mut score, -9.);
        let mut levels = Vec::new();
        score
            .worker
            .drain(&score.live.plan, &queue, |write| {
                let Write::Controls(values) = write else {
                    panic!("a fader edit retried the restoration")
                };
                levels.extend(values);
                Ok(())
            })
            .unwrap();
        if accept {
            assert_eq!(levels, [(channel, -9.)]);
        } else {
            assert!(levels.is_empty());
            assert_eq!(queue.lock().audible_graph.as_ref(), Some(&removed));
        }
        assert!(score.history.dirty());
    }
}

#[test]
fn committed_compiled_faders_survive_whole_strip_removal_and_undo() {
    for index in 0..3 {
        let mut score = start();
        let queue = score.live.queue();
        let initial = score.history.document().mixer_snapshot().channels;
        let target = initial[index].id.clone();
        let parameter = score
            .history
            .document()
            .mixer_control_parameter_id(&target, None)
            .unwrap()
            .to_owned();
        compiled_edit(
            &mut score,
            MixerEdit::SetChannelLevel { target, level: -9. },
        );
        let trimmed = score.history.document().mixer_snapshot().channels;
        // Queue removal before delivery. Only the ordinary control receipt
        // ahead of this barrier can authorize the trim.
        compiled_edit(
            &mut score,
            MixerEdit::RemoveSubchannel {
                target: initial[1].id.clone(),
            },
        );
        let mut writes = Vec::new();
        score
            .worker
            .drain(&score.live.plan, &queue, |write| match write {
                Write::Controls(values) => {
                    let channel = &score
                        .live
                        .plan
                        .controls
                        .iter()
                        .find(|c| c.owner == initial[index].id && c.parameter_id == parameter)
                        .unwrap()
                        .channel;
                    assert_eq!(values, [(channel.clone(), -9.)]);
                    writes.push("trim");
                    Ok(())
                }
                Write::Routing(update) => {
                    queue.deliver_routing_with(update, &Log::default(), |candidate, _| {
                        assert!(candidate.effect().processors.is_empty());
                        writes.push("remove");
                        gain_receipt(candidate.revision(), 1)
                    })
                }
                _ => panic!("expected an ordinary trim and a removal"),
            })
            .unwrap();
        assert_eq!(writes, ["trim", "remove"]);
        assert_eq!(queue.lock().audible_graph.as_ref().unwrap().strips.len(), 2);
        travel(&mut score, false);
        score.route(false);
        check(&queue, true, true);
        assert_eq!(score.history.document().mixer_snapshot().channels, trimmed);
        assert_eq!(
            queue.lock().audible_graph.as_ref().unwrap().strips[index].level_db,
            -9.
        );
        assert!(queue.lock().pending.is_empty());
    }
}
