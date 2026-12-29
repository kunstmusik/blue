//! No routing edit between admission and the first assignment.
use super::*;

fn startup() -> (Score, DynamicMixerTarget) {
    let xml = crate::test_support::saved_shared_send(&shared_xml(), MixerTap::Post);
    let score = launch(&xml);
    let send = score.target(Kind::Send);
    assert_eq!(send.amount, 0.375);
    (score, send)
}

#[test]
fn saved_send_assignment_uses_the_seeded_shared_clock_and_only_acknowledged_revisions() {
    let (mut score, send) = startup();
    let queue = score.live.queue();
    // Simulate the targets of the host receipt. The silent playback test
    // supplies real handles and exercises the preview and restore paths.
    queue
        .lock()
        .dynamic_lanes
        .refresh(false, true, vec![send.clone()]);
    let id = &send.parameter_id;
    let applied = || queue.lock().dynamic_lanes.applied_revision(id);
    let locked = || queue.lock().dynamic_lanes.locked(id);
    score.automate(assign(&send));
    let assignment = score.history.document().revision();
    assert!(locked());
    assert_eq!(applied(), None);
    assert_eq!(score.drain(None), [(Kind::Send, Some(send.amount))]);
    assert_eq!(applied(), Some(assignment));

    score.automate(AutomationEdit::InsertPoint {
        owner: send.owner.clone(),
        id: id.clone(),
        index: 1,
        time: 4.,
        value: 0.875,
    });
    let edit = score.history.document().revision();
    assert_eq!(applied(), Some(assignment));
    let mut points = None;
    score
        .worker
        .drain(&score.live.plan, &queue, |write| {
            let Write::DynamicAutomation(target, Some(curve)) = write else {
                panic!("unexpected compiled writer")
            };
            assert_eq!(target, send);
            assert!(points.replace(curve.points).is_none());
            Ok(())
        })
        .unwrap();
    assert_eq!(points.unwrap(), [(0., send.amount), (4., 0.875)]);
    assert_eq!(applied(), Some(edit));
    assert!(queue.take_notice().is_none());

    score.automate(release(&send));
    assert!(locked());
    assert_eq!(applied(), Some(edit));
    assert_eq!(score.drain(None), [(Kind::Send, None)]);
    assert_eq!(applied(), None);
    assert!(!locked());
}

#[test]
fn saved_send_cannot_borrow_a_replaced_receipt_or_report_a_rejected_curve() {
    for stale in [false, true] {
        let (mut score, send) = startup();
        let queue = score.live.queue();
        queue
            .lock()
            .dynamic_lanes
            .refresh(false, true, vec![send.clone()]);
        score.automate(assign(&send));
        assert!(queue.lock().dynamic_lanes.locked(&send.parameter_id));
        if stale {
            let mut replacement = send.clone();
            replacement.incarnation += 1;
            queue
                .lock()
                .dynamic_lanes
                .refresh(false, true, vec![replacement]);
            assert!(score.drain(None).is_empty());
        } else {
            assert_eq!(
                score.drain(Some(Kind::Send)),
                [(Kind::Send, Some(send.amount))]
            );
        }
        assert!(!queue.lock().dynamic_lanes.locked(&send.parameter_id));
        assert!(
            queue
                .take_notice()
                .unwrap()
                .contains("turn Project Audio off")
        );
    }
}

#[test]
fn saved_send_releases_after_an_in_flight_point_defers_an_unrelated_subchannel() {
    let (mut score, send) = startup();
    let queue = score.live.queue();
    queue
        .lock()
        .dynamic_lanes
        .refresh(false, true, vec![send.clone()]);
    score.automate(assign(&send));
    assert_eq!(score.drain(None), [(Kind::Send, Some(send.amount))]);
    score.automate(AutomationEdit::MovePoint {
        owner: send.owner.clone(),
        id: send.parameter_id.clone(),
        index: 0,
        time: 0.,
        value: 0.875,
    });
    let edit = score.history.document().revision();
    let plan = score.live.plan.clone();
    let mut worker = std::mem::take(&mut score.worker);
    let mut delivered = false;
    worker
        .drain(&plan, &queue, |write| {
            let Write::DynamicAutomation(target, Some(curve)) = write else {
                panic!("expected only the point edit")
            };
            assert!(!delivered);
            delivered = true;
            assert_eq!(target, send);
            assert_eq!(curve.points, [(0., 0.875), (1., 0.875)]);
            // The UI edits the graph after dequeue but before acknowledgement.
            compiled_edit(&mut score, MixerEdit::AddSubchannel {});
            Ok(())
        })
        .unwrap();
    score.worker = worker;
    assert!(delivered);
    let deferred = score.history.document().revision();
    assert_eq!(
        queue
            .lock()
            .dynamic_lanes
            .applied_revision(&send.parameter_id),
        Some(edit)
    );
    assert_eq!(queue.lock().dynamic_lanes.deferred_topology, Some(deferred));
    assert!(score.drain(None).is_empty());
    score.automate(release(&send));
    assert_eq!(score.drain(None), [(Kind::Send, None)]);
    assert!(!queue.lock().dynamic_lanes.locked(&send.parameter_id));
    assert_eq!(queue.lock().dynamic_lanes.deferred_topology, Some(deferred));
    assert_eq!(score.history.document().mixer_snapshot().channels.len(), 4);
}

#[test]
fn undo_of_unsupported_saved_send_assignment_does_not_release_an_unowned_lane() {
    let (mut score, send) = startup();
    let queue = score.live.queue();
    queue
        .lock()
        .dynamic_lanes
        .refresh(false, true, vec![send.clone()]);
    score.automate(assign(&send));
    let mut requests = 0;
    score
        .worker
        .drain(&score.live.plan, &queue, |write| {
            let Write::DynamicAutomation(target, Some(_)) = write else {
                panic!("expected only an assignment")
            };
            assert_eq!(target, send);
            requests += 1;
            Err(DeliveryError::Unsupported)
        })
        .unwrap();
    assert_eq!(requests, 1);
    assert!(
        queue
            .take_notice()
            .unwrap()
            .contains("turn Project Audio off")
    );
    assert!(!queue.lock().dynamic_lanes.locked(&send.parameter_id));
    score.history.travel(false).unwrap().unwrap();
    score.follow(true);
    assert!(score.drain(None).is_empty());
    assert!(!queue.lock().dynamic_lanes.locked(&send.parameter_id));
    assert_eq!(score.target(Kind::Send), send);
    assert!(!score.history.dirty());
}
