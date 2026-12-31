//! Only the initial route and each accepted edit get simulated receipts.
//! No graph may borrow a pending, declined or stale automation writer.
use super::*;

fn travel(score: &mut Score, redo: bool) {
    score.history.travel(redo).unwrap().unwrap();
    let kind = score.history.live_change(!redo).unwrap();
    assert!(!score.live.commit(score.history.document(), kind));
    score.route(false);
}

fn remaining_amount(score: &Score, owner: &str) -> Option<f64> {
    score
        .live
        .queue()
        .lock()
        .gate_owners
        .as_ref()
        .unwrap()
        .controls()
        .iter()
        .find(|control| control.owner == owner && control.kind == Kind::Send)
        .map(|control| control.amount)
}

fn point(send: &DynamicMixerTarget) -> AutomationEdit {
    AutomationEdit::MovePoint {
        owner: send.owner.clone(),
        id: send.parameter_id.clone(),
        index: 0,
        time: 0.,
        value: 0.375,
    }
}

#[test]
fn held_send_and_level_survive_parallel_strip_and_send_history() {
    let mut score = launcher();
    let queue = score.live.queue();
    let send = score.target(Kind::Send);
    let level = score.target(Kind::Level);
    score.automate(assign(&send));
    score.automate(AutomationEdit::InsertPoint {
        owner: send.owner.clone(),
        id: send.parameter_id.clone(),
        index: 1,
        time: 4.,
        value: 0.,
    });
    score.automate(assign(&level));
    assert_eq!(
        score.drain(None),
        [
            (Kind::Send, Some(send.amount)),
            (Kind::Send, Some(send.amount)),
            (Kind::Level, Some(level.amount))
        ]
    );

    compiled_edit(&mut score, MixerEdit::AddSubchannel {});
    score.route(false);
    let channels = score.history.document().mixer_snapshot().channels;
    let other = channels[2].id.clone();
    compiled_edit(
        &mut score,
        MixerEdit::SetChannelLevel {
            target: other.clone(),
            level: -18.,
        },
    );
    score.route(false);
    assert!(
        queue
            .lock()
            .gate_owners
            .as_ref()
            .unwrap()
            .controls()
            .iter()
            .any(|t| t.owner == other && t.kind == Kind::Level && t.amount == -18.)
    );
    compiled_edit(
        &mut score,
        MixerEdit::AddSend {
            channel: channels[0].id.clone(),
            tap: MixerTap::Pre,
            destination: other,
        },
    );
    score.route(false);
    let target = score.history.document().mixer_snapshot().channels[0].pre[0]
        .id
        .clone();
    let original = remaining_amount(&score, &target).unwrap();
    travel(&mut score, false);
    assert_eq!(remaining_amount(&score, &target), None);
    travel(&mut score, true);
    assert_eq!(remaining_amount(&score, &target), Some(original));
    compiled_edit(
        &mut score,
        MixerEdit::SetSendAmount {
            target: target.clone(),
            amount: 0.375,
        },
    );
    score.route(false);
    travel(&mut score, false);
    assert_eq!(remaining_amount(&score, &target), Some(original));
    travel(&mut score, true);
    assert_eq!(remaining_amount(&score, &target), Some(0.375));
    for lane in [&send, &level] {
        let state = queue.lock();
        assert!(
            state
                .gate_owners
                .as_ref()
                .unwrap()
                .controls()
                .contains(lane)
        );
        assert!(state.dynamic_lanes.locked(&lane.parameter_id));
    }
    assert!(queue.take_notice().is_none());
    score.automate(AutomationEdit::Select {
        owner: send.owner.clone(),
        id: send.parameter_id.clone(),
    });
    score.automate(point(&send));
    assert_eq!(score.drain(None), [(Kind::Send, Some(0.375))]);
    score.automate(release(&send));
    score.automate(release(&level));
    assert_eq!(score.drain(None), [(Kind::Send, None), (Kind::Level, None)]);
    for lane in [&send, &level] {
        assert!(!queue.lock().dynamic_lanes.locked(&lane.parameter_id));
    }
}

#[test]
fn a_pending_or_refused_shared_point_cannot_authorize_an_extra_path() {
    for pending in [true, false] {
        let mut score = launcher();
        let queue = score.live.queue();
        let send = score.target(Kind::Send);
        score.automate(assign(&send));
        assert_eq!(score.drain(None), [(Kind::Send, Some(send.amount))]);
        score.automate(point(&send));
        if !pending {
            assert_eq!(score.drain(Some(Kind::Send)), [(Kind::Send, Some(0.375))]);
            queue.take_notice();
        }
        compiled_edit(&mut score, MixerEdit::AddSubchannel {});
        assert!(
            queue
                .take_notice()
                .unwrap()
                .contains("turn Project Audio off")
        );
        if pending {
            assert_eq!(score.drain(None), [(Kind::Send, Some(0.375))]);
        } else {
            assert!(score.drain(None).is_empty());
        }
        assert!(queue.lock().dynamic_lanes.locked(&send.parameter_id));
        assert_eq!(score.target(Kind::Send), send);
    }
}

#[test]
fn a_shared_route_rechecks_the_clock_and_gate_receipt_at_delivery() {
    for lost_clock in [true, false] {
        let mut score = launcher();
        let queue = score.live.queue();
        let send = score.target(Kind::Send);
        score.automate(assign(&send));
        assert_eq!(score.drain(None), [(Kind::Send, Some(send.amount))]);
        compiled_edit(&mut score, MixerEdit::AddSubchannel {});
        if lost_clock {
            queue.lock().shared_routes = None;
        } else {
            queue.lock().dynamic_lanes.refresh(true, true, Vec::new());
        }
        let mut checked = false;
        score
            .worker
            .drain(&score.live.plan, &queue, |write| {
                let Write::Routing(update) = write else {
                    panic!("unrelated writer")
                };
                checked = true;
                queue.deliver_routing_with(update, &Log::default(), |_, _| panic!("stale proposal"))
            })
            .unwrap();
        assert!(checked);
        assert_eq!(score.target(Kind::Send), send);
        assert!(queue.lock().dynamic_lanes.locked(&send.parameter_id));
    }
}

fn undo_pending(score: &mut Score) {
    score.history.travel(false).unwrap().unwrap();
    let kind = score.history.live_change(true).unwrap();
    assert!(!score.live.commit(score.history.document(), kind));
}

#[test]
fn undo_a_queued_or_in_flight_parallel_send_after_either_receipt() {
    for (in_flight, refused) in [(false, false), (true, false), (true, true)] {
        let mut score = launcher();
        let queue = score.live.queue();
        let send = score.target(Kind::Send);
        score.automate(assign(&send));
        assert_eq!(score.drain(None), [(Kind::Send, Some(send.amount))]);
        compiled_edit(&mut score, MixerEdit::AddSubchannel {});
        score.route(false);
        if !in_flight {
            let owner = score.target(Kind::Level).owner;
            compiled_edit(
                &mut score,
                MixerEdit::SetChannelGates {
                    target: owner,
                    muted: Some(true),
                    solo: None,
                },
            );
            score.route(true);
        }
        let before = queue.lock().gate_owners.clone().unwrap();
        let channels = score.history.document().mixer_snapshot().channels;
        compiled_edit(
            &mut score,
            MixerEdit::AddSend {
                channel: channels[0].id.clone(),
                tap: MixerTap::Pre,
                destination: channels[2].id.clone(),
            },
        );
        let extra = score.history.document().mixer_snapshot().channels[0].pre[0]
            .id
            .clone();
        if !in_flight {
            undo_pending(&mut score);
        }
        let Some(Pending::Routing(first)) = queue.lock().pending.pop_front() else {
            panic!("missing addition")
        };
        let mut sent = false;
        queue
            .deliver_routing_with(first, &Log::default(), |candidate, _| {
                sent = true;
                if in_flight {
                    undo_pending(&mut score);
                }
                if refused {
                    return Err(DeliveryError::Rejected("declined addition".into()));
                }
                gain_receipt(candidate.revision(), u64::from(candidate.revision()))
            })
            .unwrap();
        assert!(sent);
        {
            let mut state = queue.lock();
            if refused {
                state.dynamic_lanes.receipt(false, false, None);
            } else {
                let controls = state.gate_owners.as_ref().unwrap().controls().to_vec();
                state.dynamic_lanes.refresh(false, true, controls);
            }
        }
        assert_eq!(remaining_amount(&score, &extra).is_some(), !refused);
        score.route(false);
        assert!(before.same_switches(queue.lock().gate_owners.as_ref().unwrap()));
        assert_eq!(remaining_amount(&score, &extra), None);
        assert_eq!(score.target(Kind::Send), send);
        assert!(queue.lock().dynamic_lanes.locked(&send.parameter_id));
        score.automate(point(&send));
        assert_eq!(score.drain(None), [(Kind::Send, Some(0.375))]);
        score.automate(release(&send));
        assert_eq!(score.drain(None), [(Kind::Send, None)]);
    }
}

#[test]
fn a_deferred_pre_send_cannot_follow_a_compiled_fader_after_last_handback() {
    enum Block {
        PendingPoint,
        Assignment,
        Publication,
    }
    for block in [Block::PendingPoint, Block::Assignment, Block::Publication] {
        let mut score = launcher();
        let queue = score.live.queue();
        let send = score.target(Kind::Send);
        if matches!(block, Block::Publication) {
            let owner = score.target(Kind::Level).owner;
            compiled_edit(
                &mut score,
                MixerEdit::SetChannelGates {
                    target: owner,
                    muted: Some(true),
                    solo: None,
                },
            );
            score.route(true);
        }
        let before = queue.lock().gate_owners.clone().unwrap();
        score.automate(assign(&send));
        let refusal = matches!(block, Block::Assignment).then_some(Kind::Send);
        assert_eq!(score.drain(refusal), [(Kind::Send, Some(send.amount))]);
        queue.take_notice();
        if matches!(block, Block::PendingPoint) {
            score.automate(point(&send));
        }
        let channels = score.history.document().mixer_snapshot().channels;
        compiled_edit(
            &mut score,
            MixerEdit::AddSend {
                channel: channels[0].id.clone(),
                tap: MixerTap::Pre,
                destination: channels.last().unwrap().id.clone(),
            },
        );
        let extra = score.history.document().mixer_snapshot().channels[0].pre[0]
            .id
            .clone();
        if matches!(block, Block::Publication) {
            let Some(Pending::Routing(request)) = queue.lock().pending.pop_front() else {
                panic!("missing route")
            };
            queue
                .deliver_routing_with(request, &Log::default(), |_, _| {
                    Err(DeliveryError::Rejected("route refused".into()))
                })
                .unwrap();
            let mut state = queue.lock();
            state.dynamic_lanes.receipt(false, false, None);
            state.dynamic_lanes.topology_pending = false;
            state.dynamic_pending = false;
        }
        assert!(
            queue
                .take_notice()
                .unwrap()
                .contains("turn Project Audio off")
        );
        if matches!(block, Block::PendingPoint) {
            assert_eq!(score.drain(None), [(Kind::Send, Some(0.375))]);
        }
        score.automate(release(&send));
        if matches!(block, Block::Assignment) {
            assert!(score.drain(None).is_empty());
        } else {
            assert_eq!(score.drain(None), [(Kind::Send, None)]);
        }
        if matches!(block, Block::PendingPoint) {
            // The successor now projects strictly, but the missing Pre Send
            // still prevents a full graph. The dynamic level needs a notice.
            let level = score.target(Kind::Level);
            compiled_edit(
                &mut score,
                MixerEdit::SetChannelLevel {
                    target: level.owner.clone(),
                    level: 12.,
                },
            );
            assert!(score.drain(None).is_empty());
            assert!(
                queue
                    .take_notice()
                    .unwrap()
                    .contains("turn Project Audio off")
            );
            assert!(queue.lock().dynamic_lanes.deferred_manual.is_some());
            assert_eq!(score.target(Kind::Level), level);
            compiled_edit(
                &mut score,
                MixerEdit::SetChannelLevel {
                    target: level.owner,
                    level: level.amount,
                },
            );
            assert!(score.drain(None).is_empty());
            queue.take_notice();
        }
        compiled_edit(
            &mut score,
            MixerEdit::SetChannelLevel {
                target: channels[0].id.clone(),
                level: -1.,
            },
        );
        let mut levels = Vec::new();
        score
            .worker
            .drain(&score.live.plan, &queue, |write| {
                let Write::Controls(values) = write else {
                    panic!("deferred Send published")
                };
                levels.extend(values.into_iter().map(|(_, value)| value));
                Ok(())
            })
            .unwrap();
        assert_eq!(levels, [-1.]);
        assert!(remaining_amount(&score, &extra).is_none());
        compiled_edit(&mut score, MixerEdit::RemoveEntry { target: extra });
        score.route(false);
        assert!(before.same_switches(queue.lock().gate_owners.as_ref().unwrap()));
        assert!(queue.lock().dynamic_lanes.deferred_topology.is_none());
        compiled_edit(&mut score, MixerEdit::AddSubchannel {});
        score.route(false);
    }
}

#[test]
fn a_queued_mute_cannot_authorize_an_extra_send_before_undo() {
    let mut score = launcher();
    let queue = score.live.queue();
    let send = score.target(Kind::Send);
    score.automate(assign(&send));
    assert_eq!(score.drain(None), [(Kind::Send, Some(send.amount))]);
    compiled_edit(&mut score, MixerEdit::AddSubchannel {});
    score.route(false);
    let channels = score.history.document().mixer_snapshot().channels;
    let before = queue.lock().gate_owners.clone().unwrap();
    compiled_edit(
        &mut score,
        MixerEdit::SetChannelGates {
            target: channels[1].id.clone(),
            muted: Some(true),
            solo: None,
        },
    );
    compiled_edit(
        &mut score,
        MixerEdit::AddSend {
            channel: channels[0].id.clone(),
            tap: MixerTap::Pre,
            destination: channels[2].id.clone(),
        },
    );
    let extra = score.history.document().mixer_snapshot().channels[0].pre[0]
        .id
        .clone();
    assert!(
        queue
            .take_notice()
            .unwrap()
            .contains("turn Project Audio off")
    );
    assert_eq!(queue.lock().pending.len(), 1);
    undo_pending(&mut score);
    assert_eq!(queue.lock().pending.len(), 2);
    // Simulate the two native receipts in order. The only graph allowed
    // behind the gate restores the original paths with the new switches.
    let restore = queue.lock().pending.pop_back().unwrap();
    score.route(true);
    let muted = queue.lock().gate_owners.clone().unwrap();
    assert!(!before.same_switches(&muted));
    queue.lock().pending.push_back(restore);
    score.route(false);
    assert!(muted.same_switches(queue.lock().gate_owners.as_ref().unwrap()));
    assert_eq!(remaining_amount(&score, &extra), None);
    assert!(!queue.lock().dynamic_lanes.restricted());
    assert!(queue.lock().dynamic_lanes.deferred_topology.is_none());
    assert!(queue.lock().dynamic_lanes.locked(&send.parameter_id));
    travel(&mut score, true);
    assert!(remaining_amount(&score, &extra).is_some());
}

#[test]
fn queued_points_follow_only_the_confirmed_shared_route_and_original_send() {
    for (refuse, stale, handback) in [
        (false, false, false),
        (true, false, false),
        (false, true, false),
        (false, false, true),
    ] {
        let mut score = launcher();
        let queue = score.live.queue();
        let send = score.target(Kind::Send);
        score.automate(assign(&send));
        assert_eq!(score.drain(None), [(Kind::Send, Some(send.amount))]);
        compiled_edit(
            &mut score,
            MixerEdit::DuplicateSend {
                target: send.owner.clone(),
            },
        );
        let revision = score.history.document().revision();
        let copy = &score.history.document().mixer_snapshot().channels[0].post[1];
        let manual = copy.send.as_ref().unwrap();
        assert_ne!(copy.id, send.owner);
        assert_ne!(manual.parameter_id, send.parameter_id);
        assert!(!manual.amount_automated);
        score.automate(point(&send));
        if handback {
            score.automate(release(&send));
            score.history.travel(false).unwrap().unwrap();
            score.follow(true);
        }
        let latest = score.history.document().revision();
        let Some(Pending::Routing(request)) = queue.lock().pending.pop_front() else {
            panic!("missing duplicate route")
        };
        let mut published = false;
        queue
            .deliver_routing_with(request, &Log::default(), |candidate, _| {
                assert_eq!(candidate.revision(), revision);
                published = true;
                if refuse {
                    return Err(DeliveryError::Rejected("refused addition".into()));
                }
                gain_receipt(revision, u64::from(revision))
            })
            .unwrap();
        assert!(published);
        {
            let mut state = queue.lock();
            if refuse {
                state.dynamic_lanes.receipt(false, false, None);
            } else {
                let controls = state.gate_owners.as_ref().unwrap().controls().to_vec();
                state.dynamic_lanes.refresh(false, true, controls);
            }
            state
                .dynamic_lanes
                .finish_topology(revision + u32::from(stale), !refuse);
            state.dynamic_lanes.topology_pending = false;
            state.dynamic_pending = false;
            assert!(state.dynamic_lanes.locked(&send.parameter_id));
            assert!(!state.dynamic_lanes.locked(&manual.parameter_id));
        }
        score.worker.refresh_retained(&queue).unwrap();
        let mut writes = Vec::new();
        score
            .worker
            .drain(&score.live.plan, &queue, |write| {
                let Write::DynamicAutomation(target, curve) = write else {
                    panic!("unexpected write")
                };
                assert_eq!(target, send);
                writes.push(curve.map(|c| c.points[0].1));
                Ok(())
            })
            .unwrap();
        if refuse || stale {
            assert!(writes.is_empty());
            assert!(queue.take_notice().is_some());
        } else {
            if handback {
                assert_eq!(writes, [Some(0.375), None, Some(0.375)]);
            } else {
                assert_eq!(writes, [Some(0.375)]);
            }
            assert_eq!(
                queue
                    .lock()
                    .dynamic_lanes
                    .applied_revision(&send.parameter_id),
                Some(latest)
            );
            assert_eq!(remaining_amount(&score, &copy.id), Some(manual.amount));
            assert!(queue.take_notice().is_none());
        }
        assert!(queue.lock().dynamic_lanes.locked(&send.parameter_id));
    }
}
