//! Exercise the same lease that a detached BSB knob hands to the worker.
//! The deterministic transport records private writes, not audible samples.
use super::*;
use crate::engine::{
    Player,
    live::{Preview, PreviewControl},
};

fn targets(line: &LiveMixerGainAutomation, value: f64) -> Vec<(String, String, f64)> {
    vec![(
        line.owner.clone(),
        line.binding.parameter_id().into(),
        value,
    )]
}

fn gesture(
    player: &Player,
    doc: &ProjectDocument,
    line: &LiveMixerGainAutomation,
    value: f64,
) -> Option<Preview> {
    player.preview(doc.document_id(), doc.revision(), targets(line, value))
}

fn ready() -> (ProjectDocument, Player, Delivery, LiveMixerGainAutomation) {
    let (doc, live, mut delivery, line, _) = pending(false);
    let mut player = Player::default();
    player.enable_preview_test(&doc);
    player.live = Some(live);
    assert!(gesture(&player, &doc, &line, 0.5).is_none());
    let manual = acknowledge(player.live.as_ref().unwrap(), &mut delivery, &line);
    (doc, player, delivery, manual)
}

fn motions(player: &Player, delivery: &mut Delivery) -> Vec<f64> {
    let live = player.live.as_ref().unwrap();
    let queue = live.queue();
    let mut values = vec![];
    delivery
        .drain(&live.plan, &queue, |write| {
            let Write::Dynamic(PreviewControl::Inserted(_), value) = write else {
                panic!("motion must use the private writer");
            };
            values.push(value);
            Ok(())
        })
        .unwrap();
    values
}

#[test]
fn coalesce_motion_and_consume_only_the_released_gesture_on_commit() {
    for final_value in [0.25, 0.375] {
        let (mut doc, mut player, mut delivery, manual) = ready();
        let drag = gesture(&player, &doc, &manual, 0.5).unwrap();
        for value in [0.125, 0.375, 0.25] {
            assert!(drag.update(targets(&manual, value)));
        }
        assert!(!drag.update(targets(&manual, f64::NAN)));
        assert!(!drag.update(vec![(manual.owner.clone(), "another".into(), 0.5)]));
        assert_eq!(motions(&player, &mut delivery), [0.25]);
        let live = player.live.as_mut().unwrap();
        let queue = live.queue();
        assert_eq!(sounding(&queue), manual);
        let edit = amount::knob(&mut doc, &manual, final_value);
        commit(&doc, live, &edit);
        assert!(!drag.update(targets(&manual, 0.75)));
        drop(drag);
        // acknowledge rejects an extra restoration before or after the amount.
        let changed = acknowledge(live, &mut delivery, &manual);
        assert_eq!(changed.manual_value, Some(final_value));
        assert!(motions(&player, &mut delivery).is_empty());
    }
}

#[test]
fn superseding_a_drag_commit_before_delivery_never_bounces_to_the_old_amount() {
    for history in [false, true] {
        let (mut doc, mut player, mut delivery, manual) = ready();
        let drag = gesture(&player, &doc, &manual, 0.25).unwrap();
        assert_eq!(motions(&player, &mut delivery), [0.25]);
        let live = player.live.as_mut().unwrap();
        let edit = amount::knob(&mut doc, &manual, 0.25);
        commit(&doc, live, &edit);
        drop(drag);
        let expected = if history {
            let undo = replay(&mut doc, live, &edit);
            replay(&mut doc, live, &undo);
            0.25
        } else {
            let keyboard = amount::knob(&mut doc, &manual, 0.375);
            commit(&doc, live, &keyboard);
            0.375
        };
        // Exactly one InsertedCurve, with no intervening restoration.
        let changed = acknowledge(live, &mut delivery, &manual);
        assert_eq!(changed.manual_value, Some(expected));
        assert!(motions(&player, &mut delivery).is_empty());
    }
}

#[test]
fn cancellation_equal_value_and_replacement_restore_only_their_own_sound() {
    let (doc, player, mut delivery, manual) = ready();
    let last = doc.revision();
    let first = gesture(&player, &doc, &manual, 0.5).unwrap();
    assert_eq!(motions(&player, &mut delivery), [0.5]);
    assert!(first.update(targets(&manual, 0.5)));
    assert!(motions(&player, &mut delivery).is_empty());
    assert!(first.update(targets(&manual, 0.75)));
    assert_eq!(motions(&player, &mut delivery), [0.75]);
    let second = gesture(&player, &doc, &manual, 0.125).unwrap();
    assert!(!first.update(targets(&manual, 0.375)));
    drop(first);
    assert_eq!(motions(&player, &mut delivery), [0.125]);
    drop(second);
    assert_eq!(motions(&player, &mut delivery), [0.75]);
    assert_eq!(doc.revision(), last);
    assert_eq!(sounding(&player.live.as_ref().unwrap().queue()), manual);
}

#[test]
fn reassignment_restores_before_mode_and_rejects_the_previous_lease() {
    let (mut doc, mut player, mut delivery, manual) = ready();
    let drag = gesture(&player, &doc, &manual, 0.5).unwrap();
    assert_eq!(motions(&player, &mut delivery), [0.5]);
    let live = player.live.as_mut().unwrap();
    assign(&mut doc, live, &manual);
    let queue = live.queue();
    let mut writes = vec![];
    delivery
        .drain(&live.plan, &queue, |write| {
            match write {
                Write::Dynamic(PreviewControl::Inserted(_), 0.75) => writes.push("restore"),
                Write::InsertedCurve(_) => writes.push("assign"),
                _ => panic!("unexpected automatic write"),
            }
            Ok(())
        })
        .unwrap();
    assert_eq!(writes, ["restore", "assign"]);
    assert_eq!(sounding(&queue).manual_value, None);
    assert!(!drag.update(targets(&manual, 0.125)));
    assert!(gesture(&player, &doc, &manual, 0.5).is_none());
    drop(drag);
    assert!(motions(&player, &mut delivery).is_empty());
}

#[test]
fn refused_commit_restores_and_a_failed_restore_stops_delivery() {
    for fail_restore in [true, false] {
        let (mut doc, mut player, mut delivery, manual) = ready();
        let drag = gesture(&player, &doc, &manual, 0.5).unwrap();
        assert_eq!(motions(&player, &mut delivery), [0.5]);
        let live = player.live.as_mut().unwrap();
        let edit = amount::knob(&mut doc, &manual, 0.25);
        commit(&doc, live, &edit);
        drop(drag);
        let queue = live.queue();
        let mut writes = vec![];
        let result = delivery.drain(&live.plan, &queue, |write| match write {
            Write::InsertedCurve(_) => {
                writes.push("amount");
                Err(DeliveryError::Rejected("amount refused".into()))
            }
            Write::Dynamic(PreviewControl::Inserted(_), 0.75) => {
                writes.push("restore");
                if fail_restore {
                    Err(DeliveryError::Fenced)
                } else {
                    Ok(())
                }
            }
            _ => panic!("unexpected fallback"),
        });
        assert_eq!(writes, ["amount", "restore"]);
        assert_eq!(result.is_err(), fail_restore);
        assert_eq!(sounding(&queue), manual);
        if !fail_restore {
            assert!(queue.take_notice().unwrap().contains("amount refused"));
            assert!(gesture(&player, &doc, &manual, 0.375).is_none());
        }
    }
}

#[test]
fn pass_end_and_equal_lane_renewal_cannot_reuse_a_stale_gesture() {
    for case in ["stop", "before", "during"] {
        let (doc, player, mut delivery, manual) = ready();
        let drag = gesture(&player, &doc, &manual, 0.5).unwrap();
        let live = player.live.as_ref().unwrap();
        let queue = live.queue();
        let renew = || {
            let mut desired = queue.lock();
            let copy = desired.gate_owners.as_deref().unwrap().clone();
            desired.gate_owners = Some(Arc::new(copy));
        };
        match case {
            "stop" => queue.finish_pass().unwrap(),
            "before" => renew(),
            _ => {}
        }
        if case != "during" {
            assert!(!drag.update(targets(&manual, 0.25)));
        }
        let mut calls = 0;
        let result = delivery.drain(&live.plan, &queue, |_| {
            calls += 1;
            renew();
            Ok(())
        });
        assert_eq!(calls, usize::from(case == "during"));
        assert_eq!(result.is_ok(), case == "stop");
        assert!(!drag.update(targets(&manual, 0.125)));
    }
}
