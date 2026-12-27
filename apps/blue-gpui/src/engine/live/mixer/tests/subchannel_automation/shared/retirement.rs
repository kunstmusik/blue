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
