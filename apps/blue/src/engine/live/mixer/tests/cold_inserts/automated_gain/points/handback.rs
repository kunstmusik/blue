//! Worker receipts and history ordering, independent of the wire and PCM checks.
use super::*;
use blue_data::project::BsbEdit;

fn remove(
    doc: &mut ProjectDocument,
    live: &mut Live,
    lane: &LiveMixerGainAutomation,
) -> ProjectChange {
    submit(
        doc,
        live,
        AutomationEdit::Remove {
            owner: lane.owner.clone(),
            id: lane.binding.parameter_id().into(),
        },
    )
}

fn replay(doc: &mut ProjectDocument, live: &mut Live, change: &ProjectChange) -> ProjectChange {
    let inverse = doc.replay(&change.inverse).unwrap();
    commit(doc, live, &inverse);
    inverse
}

fn fixed(lane: &LiveMixerGainAutomation) -> LiveMixerGainAutomation {
    let mut released = lane.clone();
    released.manual_value = Some(0.75);
    released
}

#[test]
fn remove_undo_redo_retain_the_private_writer_in_both_chains() {
    for tap in [MixerTap::Pre, MixerTap::Post] {
        let (mut doc, mut live, original) = setup(tap);
        let mut delivery = Delivery::default();
        point(&mut doc, &mut live, &original);
        let line = acknowledge(&live, &mut delivery, &original);
        let release = remove(&mut doc, &mut live, &line);
        let manual = acknowledge(&live, &mut delivery, &line);
        assert_eq!(manual, fixed(&line));
        let undo = replay(&mut doc, &mut live, &release);
        assert_eq!(acknowledge(&live, &mut delivery, &manual), line);
        replay(&mut doc, &mut live, &undo);
        assert_eq!(acknowledge(&live, &mut delivery, &line), manual);
        check_gates(&mut doc, &mut live, &manual);
    }
}

// Start either transition, with its predecessor fully acknowledged.
fn pending(
    restore: bool,
) -> (
    ProjectDocument,
    Live,
    Delivery,
    LiveMixerGainAutomation,
    ProjectChange,
) {
    let (mut doc, mut live, line) = setup(MixerTap::Pre);
    let mut delivery = Delivery::default();
    let release = remove(&mut doc, &mut live, &line);
    if restore {
        let manual = acknowledge(&live, &mut delivery, &line);
        let undo = replay(&mut doc, &mut live, &release);
        (doc, live, delivery, manual, undo)
    } else {
        (doc, live, delivery, line, release)
    }
}

#[test]
fn unsent_release_or_restore_can_be_superseded_on_the_same_receipt() {
    for restore in [false, true] {
        let (mut doc, mut live, mut delivery, old, change) = pending(restore);
        let undo = replay(&mut doc, &mut live, &change);
        // Only the same-lane confirmation reaches the host.
        assert_eq!(acknowledge(&live, &mut delivery, &old), old);
        replay(&mut doc, &mut live, &undo);
        let after = acknowledge(&live, &mut delivery, &old);
        assert_eq!(after.manual_value.is_none(), restore);
        check_gates(&mut doc, &mut live, &after);
    }
}

#[test]
fn in_flight_release_or_restore_orders_its_inverse_after_acceptance_or_refusal() {
    for restore in [false, true] {
        for reject in [false, true] {
            let (mut doc, mut live, mut delivery, old, change) = pending(restore);
            let queue = live.queue();
            let plan = live.plan.clone();
            delivery
                .drain(&plan, &queue, |write| {
                    assert!(matches!(write, Write::InsertedCurve(_)));
                    replay(&mut doc, &mut live, &change);
                    assert_eq!(sounding(&queue), old);
                    if reject {
                        Err(DeliveryError::Rejected("mode refused".into()))
                    } else {
                        Ok(())
                    }
                })
                .unwrap();
            let after = sounding(&queue);
            assert_eq!(after == old, reject);
            assert_eq!(
                queue
                    .take_notice()
                    .is_some_and(|m| m.contains("mode refused")),
                reject
            );
            assert_eq!(acknowledge(&live, &mut delivery, &after), old);
            check_gates(&mut doc, &mut live, &old);
        }
    }
}

#[test]
fn stale_or_uncertain_mode_receipts_never_advance_the_writer() {
    for restore in [false, true] {
        for scenario in ["before", "during", "lost"] {
            let (_, live, mut delivery, old, _) = pending(restore);
            let queue = live.queue();
            if scenario == "before" {
                queue.lock().epoch += 1;
            }
            let result = delivery.drain(&live.plan, &queue, |write| {
                assert!(matches!(write, Write::InsertedCurve(_)));
                assert_eq!(sounding(&queue), old);
                match scenario {
                    "during" => {
                        queue.lock().epoch += 1;
                        Ok(())
                    }
                    "lost" => Err(DeliveryError::Unresolved(EngineError::Timeout("handback"))),
                    _ => panic!("stale pass dispatched a mode change"),
                }
            });
            assert!(result.is_err());
            // A stale pass is already terminal, so inspect the retired receipt.
            let state = queue.0.lock().unwrap();
            assert_eq!(
                state
                    .gate_owners
                    .as_ref()
                    .unwrap()
                    .inserted_gain_automation(),
                Some(&old)
            );
        }
    }
}

#[test]
fn unrelated_compiled_edits_neither_retry_nor_fence_a_mode_change() {
    for restore in [false, true] {
        for reject in [false, true] {
            let (mut doc, mut live, mut delivery, old, change) = pending(restore);
            let queue = live.queue();
            if reject {
                delivery
                    .drain(&live.plan, &queue, |write| {
                        assert!(matches!(write, Write::InsertedCurve(_)));
                        Err(DeliveryError::Rejected("mode refused".into()))
                    })
                    .unwrap();
                assert!(queue.take_notice().unwrap().contains("mode refused"));
            }
            let patch = doc.mixer_patch(MixerEdit::SetExtraRenderTime { beats: 2. });
            let extra = doc.submit(ProjectOperation::Mixer(patch)).unwrap().unwrap();
            let mut compiled = |doc: &ProjectDocument, op: &ProjectChange| {
                assert_eq!(op.inverse.live_edit(), Some(LiveEdit::Compiled));
                live.commit(doc, LiveEdit::Compiled);
                queue.take_notice();
                assert!(queue.lock().blocked_cold_inserts.is_none());
            };
            compiled(&doc, &extra);
            let undo = doc.replay(&extra.inverse).unwrap();
            compiled(&doc, &undo);
            let after = if reject {
                assert!(queue.lock().pending.is_empty());
                assert_eq!(sounding(&queue), old);
                old.clone()
            } else {
                acknowledge(&live, &mut delivery, &old)
            };
            if restore {
                // The new render-tail edit branched history after Undo.
                // A fresh removal is valid, replaying the old Redo is not.
                remove(&mut doc, &mut live, &old);
            } else {
                replay(&mut doc, &mut live, &change);
            }
            assert_eq!(acknowledge(&live, &mut delivery, &after), old);
        }
    }
}

#[test]
fn a_released_private_pair_never_grants_generic_manual_writes() {
    let (mut doc, mut live, mut delivery, line, release) = pending(false);
    let queue = live.queue();
    let manual = acknowledge(&live, &mut delivery, &line);
    assert!(
        queue
            .lock()
            .gate_owners
            .as_ref()
            .unwrap()
            .cold_manual_gains()
            .is_empty()
    );
    let live = &mut live;
    let knob = amount::knob(&mut doc, &line, 0.25);
    commit(&doc, live, &knob);
    let changed = acknowledge(live, &mut delivery, &manual);
    assert_eq!(changed.manual_value, Some(0.25));
    let extra = doc.mixer_patch(MixerEdit::SetExtraRenderTime { beats: 2. });
    let extra = doc.submit(ProjectOperation::Mixer(extra)).unwrap().unwrap();
    let mut check = |doc: &ProjectDocument, op: &ProjectChange| {
        live.commit(doc, op.inverse.live_edit().unwrap());
        queue.take_notice();
        assert!(queue.lock().blocked_cold_inserts.is_none());
        delivery
            .drain(&live.plan, &queue, |_| panic!("unexpected manual write"))
            .unwrap();
        assert_eq!(sounding(&queue), changed);
    };
    check(&doc, &extra);
    let undo = doc.replay(&extra.inverse).unwrap();
    check(&doc, &undo);
    replay(&mut doc, live, &knob);
    assert_eq!(acknowledge(live, &mut delivery, &changed), manual);
    replay(&mut doc, live, &release);
    assert_eq!(acknowledge(live, &mut delivery, &manual), line);
}

#[test]
fn a_point_before_release_and_a_restoration_before_a_point_require_the_first_receipt() {
    for restore in [false, true] {
        for in_flight in [false, true] {
            for reject in [false, true] {
                let (mut doc, mut live, line) = setup(MixerTap::Pre);
                let mut delivery = Delivery::default();
                let before = if restore {
                    let release = remove(&mut doc, &mut live, &line);
                    let manual = acknowledge(&live, &mut delivery, &line);
                    replay(&mut doc, &mut live, &release);
                    manual
                } else {
                    point(&mut doc, &mut live, &line);
                    line.clone()
                };
                let queue = live.queue();
                let plan = live.plan.clone();
                let mut follow = || {
                    if restore {
                        point(&mut doc, &mut live, &line);
                    } else {
                        remove(&mut doc, &mut live, &line);
                    }
                };
                if !in_flight {
                    follow();
                    assert_eq!(queue.lock().pending.len(), 2);
                }
                let mut calls = 0;
                let mut deliver = |write| {
                    assert!(matches!(write, Write::InsertedCurve(_)));
                    calls += 1;
                    if calls == 1 {
                        if in_flight {
                            follow();
                        }
                        assert_eq!(sounding(&queue), before);
                        if reject {
                            return Err(DeliveryError::Rejected("prerequisite refused".into()));
                        }
                    } else {
                        assert!(!reject);
                        let current = sounding(&queue);
                        assert_eq!(current.manual_value, None);
                        assert_eq!(current == line, restore);
                    }
                    Ok(())
                };
                delivery.drain(&plan, &queue, &mut deliver).unwrap();
                if in_flight {
                    assert_eq!(queue.lock().pending.len(), 1);
                    delivery.drain(&plan, &queue, &mut deliver).unwrap();
                }
                assert_eq!(calls, if reject { 1 } else { 2 });
                assert!(queue.lock().pending.is_empty());
                queue.check().unwrap();
                let after = sounding(&queue);
                if reject {
                    assert!(queue.take_notice().unwrap().contains("deferred"));
                    assert_eq!(after, before);
                } else {
                    assert_eq!(queue.take_notice(), None);
                    assert_eq!(after.manual_value, if restore { None } else { Some(0.75) });
                    assert_ne!(after.automation.points, line.automation.points);
                    check_gates(&mut doc, &mut live, &after);
                }
            }
        }
    }
}

mod amount;
mod drag;

#[test]
fn queued_point_then_release_keeps_undo_on_a_subchannel() {
    let (mut doc, mut live, lane) = paste_confirmed(1, MixerTap::Post);
    assign(&mut doc, &mut live, &lane);
    let mut delivery = Delivery::default();
    let queue = live.queue();
    point(&mut doc, &mut live, &lane);
    let release = remove(&mut doc, &mut live, &lane);
    assert_eq!(queue.lock().pending.len(), 2);
    let mut count = 0;
    delivery
        .drain(&live.plan, &queue, |write| {
            assert!(matches!(write, Write::InsertedCurve(_)));
            count += 1;
            Ok(())
        })
        .unwrap();
    assert_eq!(count, 2);
    let manual = sounding(&queue);
    assert_eq!(manual.manual_value, Some(0.75));
    assert_ne!(manual.automation, lane.automation);
    replay(&mut doc, &mut live, &release);
    let restored = acknowledge(&live, &mut delivery, &manual);
    assert_eq!(restored.manual_value, None);
    assert_eq!(restored.automation, manual.automation);
}
