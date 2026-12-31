use super::*;
use crate::engine::live::{Delivery, Write};
use blue_data::project::AutomationEdit;

fn submit(doc: &mut ProjectDocument, live: &mut Live, edit: AutomationEdit) -> ProjectChange {
    let layer = doc.automation_snapshot().layers[0].id.clone();
    let patch = doc.automation_patch(layer, edit);
    let change = doc
        .submit(ProjectOperation::Automation(patch))
        .unwrap()
        .unwrap();
    commit(doc, live, &change);
    change
}

fn assign(doc: &mut ProjectDocument, live: &mut Live, lane: &LiveMixerGainAutomation) {
    submit(
        doc,
        live,
        AutomationEdit::Assign {
            owner: lane.owner.clone(),
            id: lane.binding.parameter_id().into(),
            enable: true,
        },
    );
}

fn point(
    doc: &mut ProjectDocument,
    live: &mut Live,
    lane: &LiveMixerGainAutomation,
) -> ProjectChange {
    submit(
        doc,
        live,
        AutomationEdit::InsertPoint {
            owner: lane.owner.clone(),
            id: lane.binding.parameter_id().into(),
            index: 1,
            time: 2.,
            value: 0.125,
        },
    )
}

fn setup(tap: MixerTap) -> (ProjectDocument, Live, LiveMixerGainAutomation) {
    let (mut doc, mut live, startup) = start();
    let queue = live.queue();
    queue.activate_mixer(&startup);
    let change = paste(&mut doc, tap);
    commit(&doc, &mut live, &change);
    let lane = receive(&queue, true).unwrap();
    // receive() simulates only the inner routing acknowledgement.
    queue.lock().dynamic_pending = false;
    assign(&mut doc, &mut live, &lane);
    assert!(queue.lock().pending.is_empty());
    (doc, live, lane)
}

fn sounding(queue: &Queue) -> LiveMixerGainAutomation {
    let state = queue.lock();
    assert!(state.manual_gains.is_empty());
    state
        .gate_owners
        .as_ref()
        .unwrap()
        .inserted_gain_automation()
        .unwrap()
        .clone()
}

fn acknowledge(
    live: &Live,
    delivery: &mut Delivery,
    before: &LiveMixerGainAutomation,
) -> LiveMixerGainAutomation {
    let queue = live.queue();
    let mut writes = 0;
    delivery
        .drain(&live.plan, &queue, |write| {
            assert!(matches!(write, Write::InsertedCurve(_)));
            assert_eq!(&sounding(&queue), before);
            writes += 1;
            Ok(())
        })
        .unwrap();
    assert_eq!(writes, 1);
    assert!(queue.lock().pending.is_empty());
    assert_eq!(queue.take_notice(), None);
    sounding(&queue)
}

#[test]
fn row_assignment_is_silent_and_points_follow_history_then_mute_and_reopen() {
    for tap in [MixerTap::Pre, MixerTap::Post] {
        let (mut doc, mut live, original) = setup(tap);
        let mut delivery = Delivery::default();
        let change = point(&mut doc, &mut live, &original);
        let changed = acknowledge(&live, &mut delivery, &original);
        assert_ne!(changed.automation.points, original.automation.points);
        assert_eq!(changed.binding, original.binding);
        assert!(
            live.state
                .manual_gain_preview(&original.owner, original.binding.parameter_id(), 0.2)
                .is_none()
        );
        let undo = doc.replay(&change.inverse).unwrap();
        commit(&doc, &mut live, &undo);
        assert_eq!(acknowledge(&live, &mut delivery, &changed), original);
        let redo = doc.replay(&undo.inverse).unwrap();
        commit(&doc, &mut live, &redo);
        assert_eq!(acknowledge(&live, &mut delivery, &original), changed);
        let source = doc.mixer_snapshot().channels[0].id.clone();
        for muted in [true, false] {
            mute(&mut doc, &mut live, &source, muted);
            assert_eq!(receive(&live.queue(), false).as_ref(), Some(&changed));
        }
    }
}

#[test]
fn refusal_does_not_leak_into_unrelated_controls_and_undo_confirms_the_old_curve() {
    let (mut doc, mut live, original) = setup(MixerTap::Post);
    let queue = live.queue();
    let mut delivery = Delivery::default();
    let change = point(&mut doc, &mut live, &original);
    delivery
        .drain(&live.plan, &queue, |write| {
            assert!(matches!(write, Write::InsertedCurve(_)));
            Err(DeliveryError::Rejected("curve refused".into()))
        })
        .unwrap();
    assert!(queue.take_notice().unwrap().contains("curve refused"));
    assert_eq!(sounding(&queue), original);
    let target = doc.mixer_snapshot().channels[0].id.clone();
    let patch = doc.mixer_patch(MixerEdit::SetChannelLevel { target, level: -3. });
    let fader = doc.submit(ProjectOperation::Mixer(patch)).unwrap().unwrap();
    commit(&doc, &mut live, &fader);
    let mut controls_only = |live: &Live| {
        delivery
            .drain(&live.plan, &queue, |write| {
                assert!(matches!(write, Write::Controls(_)));
                Ok(())
            })
            .unwrap();
        assert_eq!(sounding(&queue), original);
    };
    controls_only(&live);
    let undo = doc.replay(&fader.inverse).unwrap();
    commit(&doc, &mut live, &undo);
    controls_only(&live);
    let undo = doc.replay(&change.inverse).unwrap();
    commit(&doc, &mut live, &undo);
    assert_eq!(acknowledge(&live, &mut delivery, &original), original);
}

#[test]
fn stale_or_lost_confirmation_never_advances_a_private_writer() {
    for scenario in ["before", "during", "lost", "settle", "group"] {
        let (mut doc, mut live, original) = setup(MixerTap::Pre);
        let queue = live.queue();
        let mut delivery = Delivery::default();
        point(&mut doc, &mut live, &original);
        if scenario == "before" {
            queue.lock().epoch += 1;
        }
        if scenario == "group" {
            delivery
                .deferred
                .push([original.binding.parameter_id().to_owned(), "other".into()].into());
        }
        if scenario == "settle" {
            delivery.settle(&live.plan, &queue).unwrap();
        } else {
            let result = delivery.drain(&live.plan, &queue, |write| {
                assert!(matches!(write, Write::InsertedCurve(_)));
                match scenario {
                    "during" => {
                        queue.lock().epoch += 1;
                        Ok(())
                    }
                    "lost" => Err(DeliveryError::Unresolved(EngineError::Timeout("test"))),
                    _ => panic!("unexpected write for {scenario}"),
                }
            });
            assert_eq!(result.is_ok(), scenario == "group");
        }
        if queue.check().is_ok() {
            assert_eq!(sounding(&queue), original);
        }
    }
}

#[test]
fn unconfirmed_paste_cannot_lend_authority_to_a_point_edit() {
    let (mut doc, mut live, startup) = start();
    let queue = live.queue();
    queue.activate_mixer(&startup);
    let change = paste(&mut doc, MixerTap::Post);
    commit(&doc, &mut live, &change);
    let MixerStartup::Routing(layout, ..) = &startup else {
        panic!("expected dynamic routing")
    };
    let lane = layout
        .project_inserted_gain_automation(&live.plan, &doc)
        .unwrap();
    assign(&mut doc, &mut live, &lane);
    point(&mut doc, &mut live, &lane);
    assert_eq!(receive(&queue, true).as_ref(), Some(&lane));
    let mut delivery = Delivery::default();
    delivery
        .drain(&live.plan, &queue, |_| {
            panic!("retried an unconfirmed curve")
        })
        .unwrap();
    assert!(queue.take_notice().unwrap().contains("deferred"));
    assert_eq!(sounding(&queue), lane);
}

fn check_gates(doc: &mut ProjectDocument, live: &mut Live, expected: &LiveMixerGainAutomation) {
    let source = doc.mixer_snapshot().channels[0].id.clone();
    for muted in [true, false] {
        mute(doc, live, &source, muted);
        assert_eq!(receive(&live.queue(), false).as_ref(), Some(expected));
        assert_eq!(
            live.queue().lock().audible_graph.as_ref().unwrap().strips[0].gate,
            if muted { 0. } else { 1. }
        );
    }
}

#[test]
fn compiled_edit_neither_fences_a_pending_point_nor_retries_a_refusal() {
    for reject in [true, false] {
        let (mut doc, mut live, original) = setup(MixerTap::Post);
        let queue = live.queue();
        let mut delivery = Delivery::default();
        let change = point(&mut doc, &mut live, &original);
        let compiled = |doc: &ProjectDocument, live: &mut Live, op: &ProjectChange| {
            assert_eq!(op.inverse.live_edit(), Some(LiveEdit::Compiled));
            live.commit(doc, LiveEdit::Compiled);
            queue.take_notice();
            assert!(queue.lock().blocked_cold_inserts.is_none());
        };
        if reject {
            delivery
                .drain(&live.plan, &queue, |write| {
                    assert!(matches!(write, Write::InsertedCurve(_)));
                    Err(DeliveryError::Rejected("curve refused".into()))
                })
                .unwrap();
            assert!(queue.take_notice().unwrap().contains("curve refused"));
        }
        let patch = doc.mixer_patch(MixerEdit::SetExtraRenderTime { beats: 2. });
        let extra = doc.submit(ProjectOperation::Mixer(patch)).unwrap().unwrap();
        compiled(&doc, &mut live, &extra);
        let current = if reject {
            assert_eq!(sounding(&queue), original);
            original.clone()
        } else {
            let changed = acknowledge(&live, &mut delivery, &original);
            assert_ne!(changed, original);
            changed
        };
        let undo = doc.replay(&extra.inverse).unwrap();
        compiled(&doc, &mut live, &undo);
        assert!(queue.lock().pending.is_empty());
        let undo = doc.replay(&change.inverse).unwrap();
        commit(&doc, &mut live, &undo);
        assert_eq!(acknowledge(&live, &mut delivery, &current), original);
        check_gates(&mut doc, &mut live, &original);
    }
}

#[test]
fn undo_supersedes_an_unsent_point_and_only_confirms_the_sounding_curve() {
    let (mut doc, mut live, original) = setup(MixerTap::Pre);
    let mut delivery = Delivery::default();
    let change = point(&mut doc, &mut live, &original);
    let undo = doc.replay(&change.inverse).unwrap();
    commit(&doc, &mut live, &undo);
    // One same-lane host confirmation, which issues no native write.
    assert_eq!(acknowledge(&live, &mut delivery, &original), original);
    check_gates(&mut doc, &mut live, &original);
}

#[test]
fn undo_during_delivery_follows_the_actual_result_of_the_first_point() {
    for reject in [true, false] {
        let (mut doc, mut live, original) = setup(MixerTap::Pre);
        let queue = live.queue();
        let mut delivery = Delivery::default();
        let change = point(&mut doc, &mut live, &original);
        let plan = live.plan.clone();
        delivery
            .drain(&plan, &queue, |write| {
                assert!(matches!(write, Write::InsertedCurve(_)));
                let undo = doc.replay(&change.inverse).unwrap();
                commit(&doc, &mut live, &undo);
                assert_eq!(sounding(&queue), original);
                if reject {
                    Err(DeliveryError::Rejected("curve refused".into()))
                } else {
                    Ok(())
                }
            })
            .unwrap();
        if reject {
            assert!(queue.take_notice().unwrap().contains("curve refused"));
        }
        let current = sounding(&queue);
        assert_eq!(current == original, reject);
        assert_eq!(acknowledge(&live, &mut delivery, &current), original);
        check_gates(&mut doc, &mut live, &original);
    }
}

mod handback;
mod switches;
