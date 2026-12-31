//! Exercise the same history classification as the Score editor. Only the
//! final engine receipt is simulated, using the actual resolved route.
mod shared;
use super::*;
use crate::{
    engine::live::{Delivery, Write},
    history::ProjectHistory,
};
use blue_data::project::{AutomationEdit, DynamicMixerKind as Kind, DynamicMixerTarget};

struct Score {
    history: ProjectHistory,
    live: Live,
    worker: Delivery,
}

impl Score {
    fn start() -> Self {
        let (mut doc, mut live, startup) = dynamic::start_with_panning(true);
        live.ordinary_panners = true;
        live.queue().activate_mixer(&startup);
        let kind = dynamic::edit(&mut doc, MixerEdit::AddSubchannel {});
        assert!(!live.commit(&doc, kind));
        let mut score = Self {
            history: ProjectHistory::new(doc),
            live,
            worker: Delivery::default(),
        };
        score.route(false);
        score
    }

    fn route(&mut self, gate: bool) {
        let queue = self.live.queue();
        let mut count = 0;
        self.worker
            .drain(&self.live.plan, &queue, |write| {
                let Write::Routing(update) = write else {
                    panic!("expected a route receipt")
                };
                assert_eq!(update.switch_barrier(), gate);
                let mut revision = None;
                queue.deliver_routing_with(update, &Log::default(), |candidate, _| {
                    revision = Some(candidate.revision());
                    count += 1;
                    gain_receipt(candidate.revision(), u64::from(candidate.revision()))
                })?;
                let mut state = queue.lock();
                let targets = state.gate_owners.as_ref().unwrap().controls().to_vec();
                let fresh = revision.unwrap() >= state.dynamic_floor;
                state.dynamic_lanes.refresh(gate, fresh, targets);
                state.dynamic_lanes.topology_pending = false;
                state.dynamic_pending = false;
                Ok(())
            })
            .unwrap();
        assert_eq!(count, 1);
    }

    fn target(&self, kind: Kind) -> DynamicMixerTarget {
        self.live
            .queue()
            .lock()
            .gate_owners
            .as_ref()
            .unwrap()
            .controls()
            .iter()
            .find(|c| c.kind == kind)
            .unwrap()
            .clone()
    }

    fn automate(&mut self, edit: AutomationEdit) {
        let doc = self.history.document();
        let layer = doc.automation_snapshot().layers[0].id.clone();
        let selection = matches!(edit, AutomationEdit::Select { .. });
        let label = edit.label();
        let op = ProjectOperation::Automation(doc.automation_patch(layer, edit));
        self.history.perform(op, label, &[], None).unwrap().unwrap();
        if selection {
            let kind = self.history.live_change(false).unwrap();
            assert_eq!(kind, LiveEdit::Stored);
            self.live.commit(self.history.document(), kind);
        } else {
            self.follow(false);
        }
    }

    fn follow(&mut self, undo: bool) {
        let kind = self.history.live_change(undo).unwrap();
        assert_eq!(kind, LiveEdit::Automation);
        self.live.commit(self.history.document(), kind);
    }

    fn drain(&mut self, refused: Option<Kind>) -> Vec<(Kind, Option<f64>)> {
        let mut writes = Vec::new();
        self.worker
            .drain(&self.live.plan, &self.live.queue(), |write| {
                let Write::DynamicAutomation(target, curve) = write else {
                    panic!("unexpected compiled writer")
                };
                writes.push((target.kind, curve.map(|c| c.points[0].1)));
                if refused == Some(target.kind) {
                    Err(DeliveryError::Rejected("refused".into()))
                } else {
                    Ok(())
                }
            })
            .unwrap();
        writes
    }
}

fn assign(target: &DynamicMixerTarget) -> AutomationEdit {
    AutomationEdit::Assign {
        owner: target.owner.clone(),
        id: target.parameter_id.clone(),
        enable: true,
    }
}

fn release(target: &DynamicMixerTarget) -> AutomationEdit {
    AutomationEdit::Remove {
        owner: target.owner.clone(),
        id: target.parameter_id.clone(),
    }
}

#[test]
fn same_slot_controls_follow_history_and_gate_receipts_independently() {
    let mut score = Score::start();
    let level = score.target(Kind::Level);
    let pan = score.target(Kind::Pan);
    assert_eq!(
        (level.token, level.incarnation),
        (pan.token, pan.incarnation)
    );
    assert_ne!(level.parameter_id, pan.parameter_id);
    let queue = score.live.queue();
    let locked =
        |target: &DynamicMixerTarget| queue.lock().dynamic_lanes.locked(&target.parameter_id);
    score.automate(assign(&level));
    assert!(locked(&level) && !locked(&pan));
    score.automate(assign(&pan));
    assert!(locked(&level) && locked(&pan));
    assert_eq!(
        score.drain(None),
        [
            (Kind::Level, Some(level.amount)),
            (Kind::Pan, Some(pan.amount))
        ]
    );

    let edit = MixerEdit::SetChannelGates {
        target: level.owner.clone(),
        muted: Some(true),
        solo: None,
    };
    let patch = score.history.document().mixer_patch(edit);
    score
        .history
        .perform(ProjectOperation::Mixer(patch), "Mute", &[], None)
        .unwrap()
        .unwrap();
    score.live.commit(
        score.history.document(),
        score.history.live_change(false).unwrap(),
    );
    score.route(true);

    score.automate(AutomationEdit::Select {
        owner: level.owner.clone(),
        id: level.parameter_id.clone(),
    });
    score.automate(AutomationEdit::MovePoint {
        owner: level.owner.clone(),
        id: level.parameter_id.clone(),
        index: 0,
        time: 0.,
        value: -9.,
    });
    for redo in [false, true] {
        score.history.travel(redo).unwrap().unwrap();
        score.follow(!redo);
    }
    assert_eq!(
        score.drain(None),
        [
            (Kind::Level, Some(-9.)),
            (Kind::Level, Some(level.amount)),
            (Kind::Level, Some(-9.))
        ]
    );
    assert!(queue.take_notice().is_none());

    score.automate(release(&pan));
    score.automate(release(&level));
    assert_eq!(
        score.drain(Some(Kind::Level)),
        [(Kind::Pan, None), (Kind::Level, None)]
    );
    assert!(locked(&level) && !locked(&pan));
    assert!(score.worker.blocks_opening());
    assert!(queue.take_notice().unwrap().contains("Subchannel level"));
    for _ in 0..2 {
        score.history.travel(false).unwrap().unwrap();
        score.follow(true);
    }
    assert_eq!(
        score.drain(None),
        [(Kind::Level, Some(-9.)), (Kind::Pan, Some(pan.amount))]
    );
    assert!(locked(&level) && locked(&pan));
    assert!(!score.worker.blocks_opening());
}

#[test]
fn one_clear_cannot_release_half_of_a_subchannel() {
    let mut score = Score::start();
    let level = score.target(Kind::Level);
    let pan = score.target(Kind::Pan);
    score.automate(assign(&level));
    score.automate(assign(&pan));
    assert_eq!(score.drain(None).len(), 2);
    score.automate(AutomationEdit::Clear);
    assert!(score.drain(None).is_empty());
    let queue = score.live.queue();
    assert!(queue.take_notice().unwrap().contains("next Play"));
    for target in [level, pan] {
        assert!(queue.lock().dynamic_lanes.locked(&target.parameter_id));
    }
}

#[test]
fn missing_or_replaced_receipt_never_lends_a_subchannel_slot() {
    for missing in [true, false] {
        let mut score = Score::start();
        let mut pan = score.target(Kind::Pan);
        let queue = score.live.queue();
        if missing {
            queue.lock().dynamic_lanes.receipt(false, false, None);
        }
        score.automate(assign(&pan));
        if !missing {
            pan.incarnation += 1;
            queue
                .lock()
                .dynamic_lanes
                .refresh(true, true, vec![pan.clone()]);
        }
        assert!(score.drain(None).is_empty());
        assert!(queue.take_notice().unwrap().contains("next Play"));
        assert!(!queue.lock().dynamic_lanes.locked(&pan.parameter_id));
    }
}

#[test]
fn a_reused_slot_cannot_release_the_previous_balance_or_unlock_its_level() {
    let mut score = Score::start();
    let level = score.target(Kind::Level);
    let mut pan = score.target(Kind::Pan);
    score.automate(assign(&level));
    score.automate(assign(&pan));
    assert_eq!(score.drain(None).len(), 2);
    score.automate(release(&pan));
    pan.incarnation += 1;
    let queue = score.live.queue();
    queue
        .lock()
        .dynamic_lanes
        .refresh(false, true, vec![pan.clone()]);
    assert!(score.drain(None).is_empty());
    assert!(queue.take_notice().unwrap().contains("Subchannel Balance"));
    for target in [level, pan] {
        assert!(queue.lock().dynamic_lanes.locked(&target.parameter_id));
    }
}

fn move_balance(target: &DynamicMixerTarget, value: f64) -> AutomationEdit {
    AutomationEdit::MovePoint {
        owner: target.owner.clone(),
        id: target.parameter_id.clone(),
        index: 0,
        time: 0.,
        value,
    }
}

#[test]
fn undo_clear_recovers_only_the_complete_sounding_group() {
    for refused in [false, true] {
        let mut score = Score::start();
        let level = score.target(Kind::Level);
        let pan = score.target(Kind::Pan);
        score.automate(assign(&level));
        score.automate(assign(&pan));
        assert_eq!(score.drain(None).len(), 2);
        score.automate(move_balance(&pan, 0.25));
        assert_eq!(
            score.drain(refused.then_some(Kind::Pan)),
            [(Kind::Pan, Some(0.25))]
        );
        let queue = score.live.queue();
        queue.take_notice();
        score.automate(AutomationEdit::Clear);
        assert!(score.drain(None).is_empty());
        assert!(queue.take_notice().unwrap().contains("next Play"));
        score.history.travel(false).unwrap().unwrap();
        score.follow(true);
        assert!(score.drain(None).is_empty());
        assert_eq!(queue.take_notice().is_some(), refused);
        score.automate(move_balance(&pan, 0.75));
        if refused {
            // Undo restored the authored 0.25, but the engine never accepted it.
            assert!(score.drain(None).is_empty());
            assert!(queue.take_notice().unwrap().contains("together"));
        } else {
            assert_eq!(score.drain(None), [(Kind::Pan, Some(0.75))]);
        }
    }
}

#[test]
fn a_partial_reassignment_stays_fenced_until_both_controls_are_handed_back() {
    let mut score = Score::start();
    let level = score.target(Kind::Level);
    let pan = score.target(Kind::Pan);
    score.automate(assign(&level));
    score.automate(assign(&pan));
    assert_eq!(score.drain(None).len(), 2);
    score.automate(AutomationEdit::Clear);
    assert!(score.drain(None).is_empty());
    for target in [&level, &pan] {
        score.automate(assign(target));
        assert!(score.drain(None).is_empty());
        score.automate(release(target));
        assert_eq!(score.drain(None), [(target.kind, None)]);
    }
    score.automate(assign(&pan));
    assert_eq!(score.drain(None), [(Kind::Pan, Some(pan.amount))]);
}

#[test]
fn failed_level_handback_holds_a_sibling_until_the_level_is_confirmed() {
    let mut score = Score::start();
    let level = score.target(Kind::Level);
    let pan = score.target(Kind::Pan);
    score.automate(assign(&level));
    score.automate(assign(&pan));
    assert_eq!(score.drain(None).len(), 2);
    let queue = score.live.queue();
    score.automate(release(&level));
    score.automate(move_balance(&pan, 0.25));
    assert_eq!(score.drain(Some(Kind::Level)), [(Kind::Level, None)]);
    assert!(score.worker.blocks_opening());
    assert!(queue.take_notice().unwrap().contains("not confirmed"));
    for _ in 0..2 {
        score.history.travel(false).unwrap().unwrap();
        score.follow(true);
    }
    assert_eq!(score.drain(None), [(Kind::Level, Some(level.amount))]);
    assert!(!score.worker.blocks_opening());
    assert!(queue.take_notice().unwrap().contains("not confirmed"));
    score.automate(move_balance(&pan, 0.75));
    assert_eq!(score.drain(None), [(Kind::Pan, Some(0.75))]);
}

fn failed_level_handback() -> (Score, DynamicMixerTarget) {
    let mut score = Score::start();
    let level = score.target(Kind::Level);
    score.automate(assign(&level));
    assert_eq!(score.drain(None), [(Kind::Level, Some(level.amount))]);
    score.automate(release(&level));
    assert_eq!(score.drain(Some(Kind::Level)), [(Kind::Level, None)]);
    assert!(score.worker.blocks_opening());
    score.live.queue().take_notice();
    (score, level)
}

fn compiled_edit(score: &mut Score, edit: MixerEdit) {
    let patch = score.history.document().mixer_patch(edit);
    score
        .history
        .perform(ProjectOperation::Mixer(patch), "Adjust Mixer", &[], None)
        .unwrap()
        .unwrap();
    score.live.commit(
        score.history.document(),
        score.history.live_change(false).unwrap(),
    );
}

#[test]
fn failed_handback_defers_compiled_gain_and_pan_without_parking_or_replaying_them() {
    let (mut score, level) = failed_level_handback();
    let queue = score.live.queue();
    let target = score.history.document().mixer_snapshot().channels[0]
        .id
        .clone();
    for edit in [
        MixerEdit::SetChannelLevel {
            target: target.clone(),
            level: 3.,
        },
        MixerEdit::SetPanValue {
            target: target.clone(),
            control: blue_data::project::MixerPanControl::Position,
            value: 0.25,
        },
    ] {
        compiled_edit(&mut score, edit);
        assert!(
            queue
                .lock()
                .pending
                .iter()
                .any(|p| matches!(p, Pending::Controls(c) if c.values.iter().any(|v| v.level)))
        );
        assert!(score.drain(None).is_empty());
        assert!(queue.take_notice().unwrap().contains("next Play"));
        assert!(score.worker.declined.is_empty() && !score.worker.held_back);
    }
    score.automate(assign(&level));
    assert_eq!(score.drain(None), [(Kind::Level, Some(level.amount))]);
    assert!(!score.worker.blocks_opening());
    compiled_edit(
        &mut score,
        MixerEdit::SetChannelLevel { target, level: -3. },
    );
    let mut writes = vec![];
    score
        .worker
        .drain(&score.live.plan, &queue, |write| {
            let Write::Controls(controls) = write else {
                panic!("unexpected retry")
            };
            writes.extend(controls.into_iter().map(|(_, value)| value));
            Ok(())
        })
        .unwrap();
    assert_eq!(writes, [-3.]);
}

#[test]
fn failed_handback_revokes_compiled_preview_and_defers_automation_before_delete() {
    use crate::engine::live::Overlay;
    let (mut score, level) = failed_level_handback();
    let queue = score.live.queue();
    let master = score
        .history
        .document()
        .mixer_snapshot()
        .channels
        .pop()
        .unwrap()
        .id;
    let id = score
        .live
        .plan
        .controls
        .iter()
        .find(|c| c.owner == master && c.min == -96.)
        .unwrap()
        .parameter_id
        .clone();
    let values = score.live.state.preview_values(&master, &id, 6.).unwrap();
    assert!(values.iter().any(|v| v.level));
    {
        let mut state = queue.lock();
        state.preview = Some(Overlay {
            identity: Arc::new(()),
            values: values.into_iter().map(|v| (v.channel.clone(), v)).collect(),
            routed: Default::default(),
            dynamic: None,
        });
        state.changed = true;
    }
    assert!(score.drain(None).is_empty());
    assert!(queue.lock().preview.is_none());
    assert!(queue.take_notice().unwrap().contains("preview"));
    score.automate(AutomationEdit::Assign {
        owner: master,
        id,
        enable: true,
    });
    assert!(queue.lock().pending.iter().any(|p| matches!(p, Pending::Automation(_, _, Ok(values)) if values.iter().any(|v| v.manual_value().level))));
    assert!(score.drain(None).is_empty());
    assert!(queue.take_notice().unwrap().contains("not confirmed"));
    score.history.travel(false).unwrap().unwrap();
    score.follow(true);
    assert!(score.drain(None).is_empty());
    score.automate(assign(&level));
    assert_eq!(score.drain(None), [(Kind::Level, Some(level.amount))]);
    assert!(!score.worker.blocks_opening());
}

#[test]
fn add_a_parallel_send_and_travel_history_without_losing_the_sounding_balance() {
    let mut score = Score::start();
    let pan = score.target(Kind::Pan);
    score.automate(assign(&pan));
    assert_eq!(score.drain(None), [(Kind::Pan, Some(pan.amount))]);
    compiled_edit(&mut score, MixerEdit::AddSubchannel {});
    score.route(false);
    let channels = score.history.document().mixer_snapshot().channels;
    let other = channels[2].id.clone();
    compiled_edit(
        &mut score,
        MixerEdit::SetChannelLevel {
            target: other.clone(),
            level: -12.,
        },
    );
    score.route(false);
    compiled_edit(
        &mut score,
        MixerEdit::AddSend {
            channel: channels[0].id.clone(),
            tap: MixerTap::Post,
            destination: other,
        },
    );
    score.route(false);
    for redo in [false, true] {
        score.history.travel(redo).unwrap().unwrap();
        let kind = score.history.live_change(!redo).unwrap();
        assert!(!score.live.commit(score.history.document(), kind));
        score.route(false);
    }
    let target = score.history.document().mixer_snapshot().channels[0].post[0]
        .id
        .clone();
    compiled_edit(
        &mut score,
        MixerEdit::SetSendAmount {
            target,
            amount: 0.75,
        },
    );
    score.route(false);
    let queue = score.live.queue();
    assert!(queue.take_notice().is_none());
    assert_eq!(score.target(Kind::Pan), pan);
    assert!(queue.lock().dynamic_lanes.locked(&pan.parameter_id));
    score.automate(move_balance(&pan, 0.25));
    assert_eq!(score.drain(None), [(Kind::Pan, Some(0.25))]);
    score.automate(release(&pan));
    assert_eq!(score.drain(None), [(Kind::Pan, None)]);
    assert!(!queue.lock().dynamic_lanes.locked(&pan.parameter_id));
}

#[test]
fn a_pending_assignment_or_refused_point_cannot_authorize_a_parallel_graph() {
    for pending in [true, false] {
        let mut score = Score::start();
        let pan = score.target(Kind::Pan);
        let queue = score.live.queue();
        score.automate(assign(&pan));
        if !pending {
            assert_eq!(score.drain(None), [(Kind::Pan, Some(pan.amount))]);
            score.automate(move_balance(&pan, 0.25));
            assert_eq!(score.drain(Some(Kind::Pan)), [(Kind::Pan, Some(0.25))]);
            queue.take_notice();
        }
        compiled_edit(&mut score, MixerEdit::AddSubchannel {});
        assert!(queue.take_notice().unwrap().contains("next Play"));
        assert!(
            !queue
                .lock()
                .pending
                .iter()
                .any(|p| matches!(p, Pending::Routing(_)))
        );
        if pending {
            assert_eq!(score.drain(None), [(Kind::Pan, Some(pan.amount))]);
            // Receiving the curve now cannot silently retry the refused
            // Subchannel through a later manual fader edit.
            let new_strip = score.history.document().mixer_snapshot().channels[2]
                .id
                .clone();
            compiled_edit(
                &mut score,
                MixerEdit::SetChannelLevel {
                    target: new_strip,
                    level: -9.,
                },
            );
            assert!(score.drain(None).is_empty());
            score.history.travel(false).unwrap().unwrap();
            score.live.commit(
                score.history.document(),
                score.history.live_change(true).unwrap(),
            );
            assert!(score.drain(None).is_empty());
        }
        score.history.travel(false).unwrap().unwrap();
        let undo = score.history.live_change(true).unwrap();
        score.live.commit(score.history.document(), undo);
        if pending {
            score.route(false);
        } else {
            assert!(score.drain(None).is_empty());
            score.history.travel(false).unwrap().unwrap();
            score.follow(true);
            assert_eq!(score.drain(None), [(Kind::Pan, Some(pan.amount))]);
        }
        score.automate(release(&pan));
        assert_eq!(score.drain(None), [(Kind::Pan, None)]);
    }
}

#[test]
fn delayed_point_or_add_receipt_cannot_promote_a_deferred_subchannel_boost() {
    for adding in [false, true] {
        let mut score = Score::start();
        let queue = score.live.queue();
        let pan = score.target(Kind::Pan);
        score.automate(assign(&pan));
        assert_eq!(score.drain(None), [(Kind::Pan, Some(pan.amount))]);
        if adding {
            compiled_edit(&mut score, MixerEdit::AddSubchannel {});
        } else {
            score.automate(move_balance(&pan, 0.25));
        }
        let channels = score.history.document().mixer_snapshot().channels;
        let target = channels[if adding { 2 } else { 1 }].id.clone();
        compiled_edit(
            &mut score,
            MixerEdit::SetChannelLevel { target, level: 12. },
        );
        assert!(queue.take_notice().unwrap().contains("next Play"));
        if adding {
            score.route(false);
        } else {
            assert_eq!(score.drain(None), [(Kind::Pan, Some(0.25))]);
        }
        assert!(queue.lock().dynamic_lanes.restricted());
        compiled_edit(
            &mut score,
            MixerEdit::AddSend {
                channel: channels[0].id.clone(),
                tap: MixerTap::Post,
                destination: channels[1].id.clone(),
            },
        );
        assert!(queue.take_notice().unwrap().contains("next Play"));
        assert!(score.drain(None).is_empty());
        for restored in [false, true] {
            score.history.travel(false).unwrap().unwrap();
            let kind = score.history.live_change(true).unwrap();
            score.live.commit(score.history.document(), kind);
            if restored {
                score.route(false);
            } else {
                assert!(score.drain(None).is_empty());
            }
        }
        assert!(!queue.lock().dynamic_lanes.restricted());
        score.automate(release(&pan));
        assert_eq!(score.drain(None), [(Kind::Pan, None)]);
    }
}

#[test]
fn undo_output_restores_balance_site_even_after_independent_compiled_fader_change() {
    let mut score = Score::start();
    let queue = score.live.queue();
    let pan = score.target(Kind::Pan);
    score.automate(assign(&pan));
    assert_eq!(score.drain(None), [(Kind::Pan, Some(pan.amount))]);
    compiled_edit(&mut score, MixerEdit::AddSubchannel {});
    score.route(false);
    let channels = score.history.document().mixer_snapshot().channels;
    compiled_edit(
        &mut score,
        MixerEdit::SetChannelLevel {
            target: channels[0].id.clone(),
            level: -3.,
        },
    );
    let mut writes = vec![];
    score
        .worker
        .drain(&score.live.plan, &queue, |write| {
            let Write::Controls(controls) = write else {
                panic!("compiled fader republished the route")
            };
            writes.extend(controls.into_iter().map(|(_, value)| value));
            Ok(())
        })
        .unwrap();
    assert_eq!(writes, [-3.]);

    compiled_edit(
        &mut score,
        MixerEdit::SetOutput {
            target: pan.owner.clone(),
            destination: channels[2].id.clone(),
        },
    );
    assert!(queue.take_notice().unwrap().contains("next Play"));
    assert!(score.drain(None).is_empty());
    score.history.travel(false).unwrap().unwrap();
    let undo = score.history.live_change(true).unwrap();
    assert_eq!(undo, LiveEdit::MixerRouting);
    assert!(!score.live.commit(score.history.document(), undo));
    score.route(false);
    compiled_edit(
        &mut score,
        MixerEdit::AddSend {
            channel: channels[0].id.clone(),
            tap: MixerTap::Post,
            destination: channels[2].id.clone(),
        },
    );
    score.route(false);
    assert!(queue.lock().dynamic_lanes.locked(&pan.parameter_id));
    score.automate(move_balance(&pan, 0.25));
    assert_eq!(score.drain(None), [(Kind::Pan, Some(0.25))]);
}

#[test]
fn a_rejected_assignment_cannot_lend_a_deferred_boost_to_a_later_strict_graph() {
    let mut score = Score::start();
    let queue = score.live.queue();
    let pan = score.target(Kind::Pan);
    let level = score.target(Kind::Level);
    score.automate(assign(&pan));
    assert_eq!(
        score.drain(Some(Kind::Pan)),
        [(Kind::Pan, Some(pan.amount))]
    );
    queue.take_notice();
    assert!(!queue.lock().dynamic_lanes.locked(&pan.parameter_id));
    compiled_edit(
        &mut score,
        MixerEdit::SetChannelLevel {
            target: pan.owner.clone(),
            level: 12.,
        },
    );
    assert!(score.drain(None).is_empty());
    assert!(queue.take_notice().unwrap().contains("next Play"));
    score.automate(release(&pan));
    assert!(score.drain(None).is_empty());
    queue.take_notice();

    let channel = score.history.document().mixer_snapshot().channels[0]
        .id
        .clone();
    compiled_edit(
        &mut score,
        MixerEdit::AddSend {
            channel,
            tap: MixerTap::Post,
            destination: pan.owner.clone(),
        },
    );
    assert_blocked_graph(&mut score);
    assert_eq!(score.target(Kind::Level), level);
    let correction = MixerEdit::SetChannelLevel {
        target: level.owner,
        level: level.amount,
    };
    restore_then_add_a_new_route(&mut score, correction);
}

#[test]
fn a_deferred_send_amount_stays_fenced_after_the_last_curve_is_released() {
    let mut score = Score::start();
    let channels = score.history.document().mixer_snapshot().channels;
    compiled_edit(
        &mut score,
        MixerEdit::AddSend {
            channel: channels[0].id.clone(),
            tap: MixerTap::Post,
            destination: channels[1].id.clone(),
        },
    );
    score.route(false);
    let target = score.target(Kind::Send).owner;
    compiled_edit(
        &mut score,
        MixerEdit::SetSendAmount {
            target: target.clone(),
            amount: 0.1,
        },
    );
    score.route(false);
    let level = score.target(Kind::Level);
    score.automate(assign(&level));
    assert_eq!(score.drain(None).len(), 1);
    score.automate(AutomationEdit::MovePoint {
        owner: level.owner.clone(),
        id: level.parameter_id.clone(),
        index: 0,
        time: 0.,
        value: -6.,
    });
    compiled_edit(&mut score, MixerEdit::SetSendAmount { target, amount: 1. });
    assert!(
        score
            .live
            .queue()
            .take_notice()
            .unwrap()
            .contains("next Play")
    );
    assert_eq!(score.drain(None), [(Kind::Level, Some(-6.))]);
    score.automate(release(&level));
    assert_eq!(score.drain(None), [(Kind::Level, None)]);
    compiled_edit(&mut score, MixerEdit::AddSubchannel {});
    assert_blocked_graph(&mut score);
    assert_eq!(score.target(Kind::Send).amount, 0.1);
    let correction = MixerEdit::SetSendAmount {
        target: score.target(Kind::Send).owner,
        amount: 0.1,
    };
    restore_then_add_a_new_route(&mut score, correction);
}

fn assert_blocked_graph(score: &mut Score) {
    let queue = score.live.queue();
    let mut checked = false;
    score
        .worker
        .drain(&score.live.plan, &queue, |write| {
            let Write::Routing(update) = write else {
                panic!("unexpected writer")
            };
            checked = true;
            queue.deliver_routing_with(update, &Log::default(), |_, _| panic!("unconfirmed boost"))
        })
        .unwrap();
    assert!(checked);
    assert!(
        queue
            .take_notice()
            .unwrap()
            .contains("Restore the confirmed Mixer levels")
    );
}

fn restore_then_add_a_new_route(score: &mut Score, correction: MixerEdit) {
    // Undo the rejected graph edit. The unconfirmed gain is still authored
    // and must be corrected before another graph may advance.
    score.history.travel(false).unwrap().unwrap();
    let kind = score.history.live_change(true).unwrap();
    score.live.commit(score.history.document(), kind);
    assert_blocked_graph(score);
    compiled_edit(score, correction);
    score.route(false);
    assert!(!score.live.queue().lock().dynamic_lanes.restricted());
    compiled_edit(score, MixerEdit::AddSubchannel {});
    score.route(false);
}
