//! An amount follows the release receipt and never releases a line itself.
use super::*;

pub(super) fn knob(
    doc: &mut ProjectDocument,
    lane: &LiveMixerGainAutomation,
    value: f64,
) -> ProjectChange {
    let widget = doc.effect_snapshot(&lane.owner).unwrap().interface.widgets[1]
        .id
        .clone();
    let patch = doc.mixer_patch(MixerEdit::EditEffect {
        target: lane.owner.clone(),
        edits: vec![EffectEdit::Widget {
            edit: BsbEdit::SetValue { widget, value },
        }],
    });
    let change = doc.submit(ProjectOperation::Mixer(patch)).unwrap().unwrap();
    assert_eq!(change.inverse.live_edit(), Some(LiveEdit::Manual));
    change
}

fn change(
    doc: &mut ProjectDocument,
    live: &mut Live,
    lane: &LiveMixerGainAutomation,
    value: f64,
) -> ProjectChange {
    let edit = knob(doc, lane, value);
    commit(doc, live, &edit);
    edit
}

fn at(lane: &LiveMixerGainAutomation, value: f64) -> LiveMixerGainAutomation {
    let mut expected = lane.clone();
    expected.manual_value = Some(value);
    expected
}

#[test]
fn release_knob_and_reassignment_preserve_the_confirmed_tap_and_send_order() {
    for (strip, tap, site, before) in NEW_SITES {
        let (mut doc, mut live, lane) = paste_confirmed(strip, tap);
        let mut delivery = Delivery::default();
        assign(&mut doc, &mut live, &lane);
        assert!(live.queue().lock().pending.is_empty());
        let release = remove(&mut doc, &mut live, &lane);
        let manual = acknowledge(&live, &mut delivery, &lane);
        assert_eq!(manual, fixed(&lane));
        assert_eq!(
            live.state
                .manual_gain_preview(&lane.owner, lane.binding.parameter_id(), 0.375),
            Some((&lane.binding, 0.75)),
            "site {site}, preceding Sends {before}"
        );
        let undo = replay(&mut doc, &mut live, &release);
        assert_eq!(acknowledge(&live, &mut delivery, &manual), lane);
        replay(&mut doc, &mut live, &undo);
        assert_eq!(acknowledge(&live, &mut delivery, &lane), manual);
        change(&mut doc, &mut live, &lane, 0.375);
        let changed = acknowledge(&live, &mut delivery, &manual);
        assert_eq!(changed, at(&lane, 0.375));
        assign(&mut doc, &mut live, &lane);
        assert_eq!(acknowledge(&live, &mut delivery, &changed), lane);
    }
}

#[test]
fn amount_history_and_reassignment_keep_the_edited_line_and_its_owner() {
    for tap in [MixerTap::Pre, MixerTap::Post] {
        let (mut doc, mut live, original) = setup(tap);
        let mut delivery = Delivery::default();
        point(&mut doc, &mut live, &original);
        let line = acknowledge(&live, &mut delivery, &original);
        remove(&mut doc, &mut live, &line);
        let manual = acknowledge(&live, &mut delivery, &line);
        let edit = change(&mut doc, &mut live, &line, 0.375);
        let changed = acknowledge(&live, &mut delivery, &manual);
        assert_eq!(changed, at(&line, 0.375));
        let undo = replay(&mut doc, &mut live, &edit);
        assert_eq!(acknowledge(&live, &mut delivery, &changed), manual);
        replay(&mut doc, &mut live, &undo);
        assert_eq!(acknowledge(&live, &mut delivery, &manual), changed);
        assign(&mut doc, &mut live, &line);
        assert_eq!(acknowledge(&live, &mut delivery, &changed), line);
        check_gates(&mut doc, &mut live, &line);
    }
}

#[test]
fn only_the_latest_amount_follows_a_successful_queued_or_in_flight_release() {
    for in_flight in [false, true] {
        for reject in [false, true] {
            let (mut doc, mut live, mut delivery, line, _) = pending(false);
            let queue = live.queue();
            let plan = live.plan.clone();
            let mut competing = || {
                change(&mut doc, &mut live, &line, 0.25);
                let last = change(&mut doc, &mut live, &line, 0.5);
                let undo = replay(&mut doc, &mut live, &last);
                replay(&mut doc, &mut live, &undo);
            };
            if !in_flight {
                competing();
                assert_eq!(queue.lock().pending.len(), 2);
            }
            let mut receipts = vec![];
            let mut send = |write| {
                assert!(matches!(write, Write::InsertedCurve(_)));
                receipts.push(sounding(&queue));
                if receipts.len() == 1 {
                    if in_flight {
                        competing();
                    }
                    if reject {
                        return Err(DeliveryError::Rejected("release refused".into()));
                    }
                }
                Ok(())
            };
            delivery.drain(&plan, &queue, &mut send).unwrap();
            if in_flight {
                assert_eq!(queue.lock().pending.len(), 1);
                delivery.drain(&plan, &queue, &mut send).unwrap();
            }
            assert!(queue.lock().pending.is_empty());
            if reject {
                assert_eq!(receipts, std::slice::from_ref(&line));
                assert_eq!(sounding(&queue), line);
                assert!(queue.take_notice().unwrap().contains("release refused"));
                // The authored knob still moves, but it cannot retry release.
                let next = knob(&mut doc, &line, 0.625);
                assert!(live.commit(&doc, next.inverse.live_edit().unwrap()));
                assert!(queue.lock().pending.is_empty());
                assert_eq!(sounding(&queue), line);
            } else {
                assert_eq!(receipts, [line.clone(), fixed(&line)]);
                assert_eq!(sounding(&queue), at(&line, 0.5));
                assert_eq!(queue.take_notice(), None);
            }
        }
    }
}

#[test]
fn undo_supersedes_unsent_amount_or_follows_its_actual_receipt() {
    for scenario in ["queued", "accepted", "refused"] {
        let (mut doc, mut live, mut delivery, line, _) = pending(false);
        let manual = acknowledge(&live, &mut delivery, &line);
        let edit = change(&mut doc, &mut live, &line, 0.25);
        let queue = live.queue();
        let plan = live.plan.clone();
        let mut undo = None;
        if scenario == "queued" {
            undo = Some(replay(&mut doc, &mut live, &edit));
        } else {
            delivery
                .drain(&plan, &queue, |write| {
                    assert!(matches!(write, Write::InsertedCurve(_)));
                    assert_eq!(sounding(&queue), manual);
                    undo = Some(replay(&mut doc, &mut live, &edit));
                    if scenario == "refused" {
                        Err(DeliveryError::Rejected("amount refused".into()))
                    } else {
                        Ok(())
                    }
                })
                .unwrap();
        }
        if scenario == "refused" {
            assert!(queue.take_notice().unwrap().contains("amount refused"));
        }
        let current = sounding(&queue);
        assert_eq!(current == manual, scenario != "accepted");
        assert_eq!(acknowledge(&live, &mut delivery, &current), manual);
        replay(&mut doc, &mut live, &undo.unwrap());
        assert_eq!(acknowledge(&live, &mut delivery, &manual), at(&line, 0.25));
    }
}

#[test]
fn a_refused_amount_is_not_retried_by_a_fader_or_its_undo() {
    let (mut doc, mut live, mut delivery, line, _) = pending(false);
    let manual = acknowledge(&live, &mut delivery, &line);
    let edit = change(&mut doc, &mut live, &line, 0.375);
    let queue = live.queue();
    delivery
        .drain(&live.plan, &queue, |write| {
            assert!(matches!(write, Write::InsertedCurve(_)));
            Err(DeliveryError::Rejected("amount refused".into()))
        })
        .unwrap();
    assert!(queue.take_notice().unwrap().contains("amount refused"));
    let target = doc.mixer_snapshot().channels[0].id.clone();
    let patch = doc.mixer_patch(MixerEdit::SetChannelLevel { target, level: -3. });
    let fader = doc.submit(ProjectOperation::Mixer(patch)).unwrap().unwrap();
    commit(&doc, &mut live, &fader);
    for undo in [false, true] {
        if undo {
            replay(&mut doc, &mut live, &fader);
        }
        let mut writes = 0;
        delivery
            .drain(&live.plan, &queue, |write| {
                assert!(matches!(write, Write::Controls(_)));
                writes += 1;
                Ok(())
            })
            .unwrap();
        assert_eq!(writes, 1);
        assert_eq!(sounding(&queue), manual);
    }
    replay(&mut doc, &mut live, &edit);
    assert_eq!(acknowledge(&live, &mut delivery, &manual), manual);
}

#[test]
fn stale_or_uncertain_amount_never_advances_the_private_writer() {
    for scenario in ["before", "during", "lost"] {
        let (mut doc, mut live, mut delivery, line, _) = pending(false);
        let manual = acknowledge(&live, &mut delivery, &line);
        change(&mut doc, &mut live, &line, 0.375);
        let queue = live.queue();
        if scenario == "before" {
            queue.lock().epoch += 1;
        }
        let result = delivery.drain(&live.plan, &queue, |write| {
            assert!(matches!(write, Write::InsertedCurve(_)));
            match scenario {
                "during" => {
                    queue.lock().epoch += 1;
                    Ok(())
                }
                "lost" => Err(DeliveryError::Unresolved(EngineError::Timeout("amount"))),
                _ => panic!("a stale amount reached the worker"),
            }
        });
        assert!(result.is_err());
        let state = queue.0.lock().unwrap();
        assert_eq!(
            state
                .gate_owners
                .as_ref()
                .unwrap()
                .inserted_gain_automation(),
            Some(&manual)
        );
    }
}

#[test]
fn point_undo_preserves_the_real_restore_and_cannot_retry_its_refusal() {
    for edited in [false, true] {
        for in_flight in [false, true] {
            let (mut doc, mut live, mut delivery, line, release) = pending(false);
            let manual = acknowledge(&live, &mut delivery, &line);
            let before = if edited {
                change(&mut doc, &mut live, &line, 0.375);
                let changed = acknowledge(&live, &mut delivery, &manual);
                assert_eq!(changed, at(&line, 0.375));
                assign(&mut doc, &mut live, &line);
                changed
            } else {
                replay(&mut doc, &mut live, &release);
                manual
            };
            let queue = live.queue();
            let plan = live.plan.clone();
            let mut edit_then_undo = || {
                let edit = point(&mut doc, &mut live, &line);
                replay(&mut doc, &mut live, &edit);
            };
            if !in_flight {
                edit_then_undo();
                assert_eq!(queue.lock().pending.len(), 2);
            }
            let mut calls = 0;
            delivery
                .drain(&plan, &queue, |write| {
                    assert!(matches!(write, Write::InsertedCurve(_)));
                    calls += 1;
                    assert_eq!(calls, 1, "point Undo retried a refused restore");
                    if in_flight {
                        edit_then_undo();
                    }
                    Err(DeliveryError::Rejected("restore refused".into()))
                })
                .unwrap();
            assert_eq!(calls, 1);
            delivery
                .drain(&plan, &queue, |_| {
                    panic!("point Undo restored a refused line")
                })
                .unwrap();
            assert!(queue.lock().pending.is_empty());
            assert!(queue.take_notice().unwrap().contains("restore refused"));
            assert_eq!(sounding(&queue), before);
        }
    }
}

#[test]
fn a_pending_fader_keeps_a_later_knob_behind_the_release_barrier() {
    let (mut doc, mut live, mut delivery, line, _) = pending(false);
    let queue = live.queue();
    let target = doc.mixer_snapshot().channels[0].id.clone();
    let patch = doc.mixer_patch(MixerEdit::SetChannelLevel { target, level: -3. });
    let fader = doc.submit(ProjectOperation::Mixer(patch)).unwrap().unwrap();
    commit(&doc, &mut live, &fader);
    let edit = knob(&mut doc, &line, 0.375);
    assert!(live.commit(&doc, edit.inverse.live_edit().unwrap()));
    assert!(queue.take_notice().unwrap().contains("next Play"));
    assert!(live.follows(&doc));
    assert_eq!(
        live.state
            .manual_gain_preview(&line.owner, line.binding.parameter_id(), 0.)
            .map(|(_, fixed)| fixed),
        Some(0.375)
    );
    let mut requests = vec![];
    delivery
        .drain(&live.plan, &queue, |write| {
            match write {
                Write::InsertedCurve(_) => {
                    assert_eq!(sounding(&queue), line);
                    requests.push("release");
                }
                Write::Controls(values) => {
                    assert_eq!(sounding(&queue), fixed(&line));
                    assert_eq!(values.len(), 1);
                    assert_eq!(values[0].1, -3.);
                    requests.push("fader");
                }
                _ => panic!("unexpected delivery across the fader"),
            }
            Ok(())
        })
        .unwrap();
    assert_eq!(requests, ["release", "fader"]);
    assert!(queue.lock().pending.is_empty());
    assert_eq!(sounding(&queue), fixed(&line));
    replay(&mut doc, &mut live, &edit);
    assert_eq!(
        acknowledge(&live, &mut delivery, &fixed(&line)),
        fixed(&line)
    );
}
