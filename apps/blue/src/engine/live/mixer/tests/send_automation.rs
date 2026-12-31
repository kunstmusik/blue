//! Automation on Sends created after the Score starts.
use super::*;
use crate::engine::live::{Delivery, Write};
use blue_data::project::AutomationEdit;

#[test]
fn unconfirmed_send_automation_never_reaches_a_compiled_writer_or_a_route_token() {
    let (mut doc, mut live, startup) = dynamic::start();
    let queue = live.queue();
    queue.activate_mixer(&startup);
    let kind = dynamic::edit(&mut doc, MixerEdit::AddSubchannel {});
    assert!(!live.commit(&doc, kind));
    let channels = doc.mixer_snapshot().channels;
    let kind = dynamic::edit(
        &mut doc,
        MixerEdit::AddSend {
            channel: channels[0].id.clone(),
            tap: MixerTap::Pre,
            destination: channels[1].id.clone(),
        },
    );
    assert!(!live.commit(&doc, kind));
    let channels = doc.mixer_snapshot().channels;
    let send = &channels[0].pre[0];
    let patch = doc.automation_patch(
        doc.automation_snapshot().layers[0].id.clone(),
        AutomationEdit::Assign {
            owner: send.id.clone(),
            id: send.send.as_ref().unwrap().parameter_id.clone(),
            enable: true,
        },
    );
    doc.submit(ProjectOperation::Automation(patch))
        .unwrap()
        .unwrap();
    live.commit(&doc, LiveEdit::Automation);
    // Simulate the worker discarding both proposals before either received
    // an acknowledgement. The authored assignment must stay visible.
    queue
        .lock()
        .pending
        .retain(|edit| !matches!(edit, Pending::Routing(_)));
    Delivery::default()
        .drain(&live.plan, &queue, |_| panic!("unconfirmed writer"))
        .unwrap();
    assert!(queue.take_notice().unwrap().contains("next Play"));
}

#[test]
fn send_lane_survives_a_sibling_toggle_and_orders_assignment_and_release_after_gates() {
    exercise_send_lane(SendSequence::Confirmed);
}

#[test]
fn send_lane_survives_a_sibling_refusal_before_the_first_assignment_receipt() {
    exercise_send_lane(SendSequence::Pending);
}

#[test]
fn send_lane_survives_a_refused_destination_and_gate_receipts_before_undo() {
    exercise_send_lane(SendSequence::Destination);
}

#[test]
fn send_lane_survives_undo_before_or_after_refused_release_receipt() {
    for immediate in [false, true] {
        exercise_send_lane(SendSequence::RefusedRelease { immediate });
    }
}

#[derive(Clone, Copy, PartialEq)]
enum SendSequence {
    RefusedRelease { immediate: bool },
    Confirmed,
    Pending,
    Destination,
}

fn exercise_send_lane(sequence: SendSequence) {
    let (mut doc, mut live, startup) = dynamic::start();
    let queue = live.queue();
    queue.activate_mixer(&startup);
    let kind = dynamic::edit(&mut doc, MixerEdit::AddSubchannel {});
    assert!(!live.commit(&doc, kind));
    let channels = doc.mixer_snapshot().channels;
    let room = channels[1].id.clone();
    for tap in [MixerTap::Pre, MixerTap::Post] {
        let kind = dynamic::edit(
            &mut doc,
            MixerEdit::AddSend {
                channel: channels[0].id.clone(),
                tap,
                destination: room.clone(),
            },
        );
        assert!(!live.commit(&doc, kind));
    }
    let MixerStartup::Routing(layout, ..) = &startup else {
        unreachable!()
    };
    let mut owners = layout.dynamic_owners().unwrap();
    let mut worker = Delivery::default();
    let channels = doc.mixer_snapshot().channels;
    let entry = &channels[0].pre[0];
    let owner = entry.id.clone();
    let id = entry.send.as_ref().unwrap().parameter_id.clone();
    let mut drain = |live: &Live| {
        let mut order = vec![];
        worker
            .drain(&live.plan, &queue, |write| match write {
                Write::Routing(update) => {
                    let gate = update.switch_barrier();
                    queue.deliver_routing_with(update, &Log::default(), |mut candidate, _| {
                        owners = candidate.resolve_dynamic(&owners, 256, 1024).unwrap();
                        gain_receipt(candidate.revision(), u64::from(candidate.revision()))
                    })?;
                    let mut state = queue.lock();
                    state
                        .dynamic_lanes
                        .refresh(gate, true, owners.controls().to_vec());
                    state.dynamic_lanes.topology_pending = false;
                    state.dynamic_pending = false;
                    order.push(if gate { "gate" } else { "route" });
                    Ok(())
                }
                Write::DynamicAutomation(target, curve) => {
                    assert_eq!(target.owner, owner);
                    order.push(if curve.is_some() { "assign" } else { "release" });
                    Ok(())
                }
                Write::Controls(values) => {
                    assert_eq!(values.len(), 1);
                    assert_eq!(values[0].1, -3.);
                    order.push("fader");
                    Ok(())
                }
                _ => panic!("wrong writer"),
            })
            .unwrap();
        order
    };
    assert_eq!(drain(&live), ["route"; 3]);
    let lane = |doc: &mut ProjectDocument, live: &mut Live, edit| {
        let patch = doc.automation_patch(doc.automation_snapshot().layers[0].id.clone(), edit);
        doc.submit(ProjectOperation::Automation(patch))
            .unwrap()
            .unwrap();
        live.commit(doc, LiveEdit::Automation);
    };
    if matches!(sequence, SendSequence::Pending | SendSequence::Confirmed) {
        mute(&mut doc, &mut live, &room, true);
    }
    lane(
        &mut doc,
        &mut live,
        AutomationEdit::Assign {
            owner: owner.clone(),
            id: id.clone(),
            enable: true,
        },
    );
    if let SendSequence::RefusedRelease { immediate } = sequence {
        assert_eq!(drain(&live), ["assign"]);
        let layer = doc.automation_snapshot().layers[0].id.clone();
        let patch = doc.automation_patch(
            layer,
            AutomationEdit::Remove {
                owner: owner.clone(),
                id: id.clone(),
            },
        );
        let removed = doc
            .submit(ProjectOperation::Automation(patch))
            .unwrap()
            .unwrap();
        live.commit(&doc, LiveEdit::Automation);
        let mut order = vec![];
        let mut refuse = |write| match write {
            Write::DynamicAutomation(target, None) => {
                assert_eq!(target.owner, owner);
                order.push("release");
                Err(DeliveryError::Rejected("fixed amount refused".into()))
            }
            Write::DynamicAutomation(target, Some(_)) => {
                assert_eq!(target.owner, owner);
                order.push("restore curve");
                Ok(())
            }
            _ => panic!("wrong writer"),
        };
        if !immediate {
            worker.drain(&live.plan, &queue, &mut refuse).unwrap();
            assert!(worker.blocks_opening());
            assert!(queue.lock().dynamic_lanes.locked(&id));
        }
        let restored = doc.replay(&removed.inverse).unwrap();
        live.commit(&doc, LiveEdit::Automation);
        worker.drain(&live.plan, &queue, &mut refuse).unwrap();
        assert_eq!(order, ["release", "restore curve"]);
        assert!(!worker.blocks_opening());
        assert!(queue.lock().dynamic_lanes.locked(&id));
        doc.replay(&restored.inverse).unwrap();
        live.commit(&doc, LiveEdit::Automation);
        worker
            .drain(&live.plan, &queue, |write| {
                let Write::DynamicAutomation(target, None) = write else {
                    panic!("expected release")
                };
                assert_eq!(target.owner, owner);
                order.push("retry release");
                Ok(())
            })
            .unwrap();
        assert_eq!(order, ["release", "restore curve", "retry release"]);
        assert!(!worker.blocks_opening());
        assert!(!queue.lock().dynamic_lanes.locked(&id));
        return;
    }
    if sequence == SendSequence::Destination {
        assert_eq!(drain(&live), ["assign"]);
        let kind = dynamic::edit(
            &mut doc,
            MixerEdit::SetChannelLevel {
                target: channels[0].id.clone(),
                level: -3.,
            },
        );
        assert!(!live.commit(&doc, kind));
        assert_eq!(drain(&live), ["fader"]);
        let destination = MixerEdit::SetSendDestination {
            target: owner.clone(),
            destination: channels.last().unwrap().id.clone(),
        };
        let moved = doc
            .submit(ProjectOperation::Mixer(doc.mixer_patch(destination)))
            .unwrap()
            .unwrap();
        assert!(live.commit(&doc, LiveEdit::MixerRouting));
        queue.take_notice();
        let gate = MixerEdit::SetChannelGates {
            target: room.clone(),
            muted: Some(true),
            solo: None,
        };
        let muted = doc
            .submit(ProjectOperation::Mixer(doc.mixer_patch(gate)))
            .unwrap()
            .unwrap();
        live.commit(&doc, LiveEdit::Gates);
        assert_eq!(drain(&live), ["gate"]);
        doc.replay(&muted.inverse).unwrap();
        live.commit(&doc, LiveEdit::Gates);
        assert_eq!(drain(&live), ["gate"]);
        let restored = doc.replay(&moved.inverse).unwrap();
        assert!(!live.commit(&doc, restored.inverse.live_edit().unwrap()));
        assert_eq!(drain(&live), ["route"]);
        assert!(!queue.lock().dynamic_lanes.restricted());
        let kind = dynamic::edit(
            &mut doc,
            MixerEdit::AddSend {
                channel: channels[0].id.clone(),
                tap: MixerTap::Post,
                destination: channels.last().unwrap().id.clone(),
            },
        );
        assert!(!live.commit(&doc, kind));
        assert_eq!(drain(&live), ["route"]);
        assert!(queue.lock().dynamic_lanes.locked(&id));
        assert!(queue.take_notice().is_none());
    } else {
        if sequence == SendSequence::Confirmed {
            assert_eq!(drain(&live), ["gate", "assign"]);
        }
        let edit = MixerEdit::SetEntryEnabled {
            target: channels[0].post[0].id.clone(),
            enabled: false,
        };
        let change = doc
            .submit(ProjectOperation::Mixer(doc.mixer_patch(edit)))
            .unwrap()
            .unwrap();
        let pending = sequence == SendSequence::Pending;
        assert_eq!(live.commit(&doc, LiveEdit::MixerSendEnabled), pending);
        if !pending {
            assert_eq!(drain(&live), ["route"]);
        }
        doc.replay(&change.inverse).unwrap();
        assert_eq!(live.commit(&doc, LiveEdit::MixerSendEnabled), pending);
        if !pending {
            assert_eq!(drain(&live), ["route"]);
        }
        queue.take_notice();
        if sequence == SendSequence::Confirmed {
            lane(
                &mut doc,
                &mut live,
                AutomationEdit::MovePoint {
                    owner: owner.clone(),
                    id: id.clone(),
                    index: 0,
                    time: 0.,
                    value: 0.4,
                },
            );
            assert_eq!(drain(&live), ["assign"]);
            mute(&mut doc, &mut live, &room, false);
        }
    }
    lane(
        &mut doc,
        &mut live,
        AutomationEdit::Remove {
            owner: owner.clone(),
            id: id.clone(),
        },
    );
    assert!(queue.lock().dynamic_lanes.locked(&id));
    match sequence {
        SendSequence::Pending => assert_eq!(drain(&live), ["gate", "assign", "release"]),
        SendSequence::Confirmed => assert_eq!(drain(&live), ["gate", "release"]),
        SendSequence::Destination => assert_eq!(drain(&live), ["release"]),
        SendSequence::RefusedRelease { .. } => unreachable!(),
    }
    assert!(!queue.lock().dynamic_lanes.locked(&id));
    assert!(queue.lock().dynamic_controls.is_none());
}
