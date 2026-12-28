//! Exercise history and the ordinary Score worker with simulated native receipts.
use super::*;
use crate::engine::live::{Delivery, Overlay, Write};

fn insert(channel: &str, code: &str) -> MixerEdit {
    MixerEdit::AddEffect {
        channel: channel.into(),
        tap: MixerTap::Pre,
        edits: vec![EffectEdit::Definition {
            name: "Stereo".into(),
            inputs: 2,
            outputs: 2,
            modern: true,
            code: code.into(),
            comments: String::new(),
        }],
    }
}

fn start() -> (ProjectHistory, Live, Delivery) {
    let mut doc = saved(false);
    let room = doc.mixer_snapshot().channels[1].id.clone();
    edit(
        &mut doc,
        insert(&room, "aout1 = ain1 * 0.25\naout2 = ain2 * 0.25"),
    );
    let gain = doc.mixer_snapshot().channels[1].pre[0].id.clone();
    let plan = Arc::new(doc.to_realtime_engine_plan().unwrap());
    let startup = MixerStartup::prepare(&doc, &plan).unwrap();
    let MixerStartup::Routing(layout, _, state) = &startup else {
        panic!("expected ordered Score admission")
    };
    assert!(layout.startup_warm_transfer().is_none());
    assert!(layout.dynamic_owners().unwrap().supports_cold_placements());
    let mut live = Live::new(plan, state.as_ref().clone());
    live.queue().activate_mixer(&startup);
    let mut history = ProjectHistory::new(doc);
    let mut worker = Delivery::default();
    for action in [
        insert(&room, "aout1 delay ain1, .005\naout2 delay ain2, .005"),
        MixerEdit::SetEntryEnabled {
            target: gain,
            enabled: false,
        },
    ] {
        commit(&mut history, &mut live, action);
        route(&live, &mut worker, None, Reply::Applied);
    }
    (history, live, worker)
}

#[derive(Clone, Copy)]
enum Reply {
    Applied,
    Unchanged,
    Retained,
}

fn route(live: &Live, worker: &mut Delivery, mut level: Option<f64>, reply: Reply) {
    let queue = live.queue();
    let mut sent = false;
    let mut fader_sync = false;
    let committed = level;
    worker
        .drain(&live.plan, &queue, |write| match write {
            Write::Controls(values) => {
                assert_eq!(values.len(), 1);
                assert_eq!(Some(values[0].1), level.take());
                Ok(())
            }
            Write::Routing(update) => {
                assert!(level.is_none());
                let owners = queue.lock().gate_owners.clone().unwrap();
                queue.deliver_routing_with(update, &Log::default(), |mut proposal, _| {
                    let next = proposal.resolve_dynamic(&owners, 256, 1024).unwrap();
                    assert!(!sent);
                    if let Some(level) = committed
                        && next.retired_ordered_strip().is_none()
                    {
                        // The worker may visit the preceding fader revision.
                        // Compiled levels use Write::Controls, so the host
                        // returns no routing receipt for that graph.
                        assert!(!fader_sync);
                        fader_sync = true;
                        let state = queue.lock();
                        let previous = state.audible_graph.as_ref().unwrap();
                        assert!(same_graph(previous, proposal.graph(), 3));
                        assert_eq!(next.cold_placements(), owners.cold_placements());
                        assert_eq!(Some(proposal.effect()), state.audible_rack.as_ref());
                        assert_eq!(
                            proposal
                                .graph()
                                .strips
                                .iter()
                                .filter(|s| s.level_db == level)
                                .count(),
                            1
                        );
                        return Ok(None);
                    }
                    sent = true;
                    if matches!(reply, Reply::Unchanged) {
                        return Ok(None);
                    }
                    let revision = proposal.revision();
                    let mut receipt = gain_receipt(revision, u64::from(revision))?.unwrap();
                    receipt.retained_rack = matches!(reply, Reply::Retained);
                    Ok(Some(receipt))
                })
            }
            _ => panic!("unexpected write during ordered retirement"),
        })
        .unwrap();
    assert!(sent);
    if matches!(reply, Reply::Applied) {
        assert_eq!(queue.take_notice(), None);
    } else {
        assert!(queue.take_notice().is_some());
    }
}

#[test]
fn committed_source_subchannel_and_master_levels_survive_retirement_and_undo() {
    for index in 0..3 {
        let (mut history, mut live, mut worker) = start();
        let queue = live.queue();
        let channels = history.document().mixer_snapshot().channels;
        let target = channels[index].id.clone();
        commit(
            &mut history,
            &mut live,
            MixerEdit::SetChannelLevel { target, level: -9. },
        );
        let trimmed = history.document().mixer_snapshot().channels;
        commit(
            &mut history,
            &mut live,
            MixerEdit::RemoveSubchannel {
                target: channels[1].id.clone(),
            },
        );
        route(&live, &mut worker, Some(-9.), Reply::Applied);
        {
            let state = queue.lock();
            let owners = state.gate_owners.as_ref().unwrap();
            assert!(owners.retired_ordered_strip().is_some());
            assert_eq!(owners.cold_placements().len(), 1);
            let graph = state.audible_graph.as_ref().unwrap();
            assert_eq!(graph.strips.len(), 2);
            assert_eq!(graph.sends[0].destination, graph.strips[1].slot);
        }
        history.travel(false).unwrap().unwrap();
        assert!(!live.commit(history.document(), history.live_change(true).unwrap()));
        route(&live, &mut worker, None, Reply::Applied);
        assert_eq!(history.document().mixer_snapshot().channels, trimmed);
        let state = queue.lock();
        let owners = state.gate_owners.as_ref().unwrap();
        assert!(owners.retired_ordered_strip().is_none());
        assert_eq!(owners.cold_placements().len(), 3);
        let graph = state.audible_graph.as_ref().unwrap();
        assert_eq!(graph.strips[index].level_db, -9.);
        assert_eq!(graph.sends[0].destination, graph.strips[1].slot);
        assert!(state.pending.is_empty());
    }
}

#[test]
fn preview_restores_the_committed_level_before_removal() {
    let (mut history, mut live, mut worker) = start();
    let queue = live.queue();
    let channels = history.document().mixer_snapshot().channels;
    let target = channels[0].id.clone();
    commit(
        &mut history,
        &mut live,
        MixerEdit::SetChannelLevel {
            target: target.clone(),
            level: -9.,
        },
    );
    let id = history
        .document()
        .mixer_control_parameter_id(&target, None)
        .unwrap();
    let values = live.state.preview_values(&target, id, -12.).unwrap();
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
    let mut levels = Vec::new();
    worker
        .deliver(&live.plan, &queue, |values| {
            levels.extend(values.into_iter().map(|(_, level)| level));
            Ok(())
        })
        .unwrap();
    assert_eq!(levels, [-9., -12.]);
    commit(
        &mut history,
        &mut live,
        MixerEdit::RemoveSubchannel {
            target: channels[1].id.clone(),
        },
    );
    route(&live, &mut worker, Some(-9.), Reply::Applied);
    assert_eq!(
        queue.lock().audible_graph.as_ref().unwrap().strips[0].level_db,
        -9.
    );
}

#[test]
fn declined_trim_does_not_authorize_retirement() {
    let (mut history, mut live, mut worker) = start();
    let queue = live.queue();
    let channels = history.document().mixer_snapshot().channels;
    commit(
        &mut history,
        &mut live,
        MixerEdit::SetChannelLevel {
            target: channels[1].id.clone(),
            level: -9.,
        },
    );
    commit(
        &mut history,
        &mut live,
        MixerEdit::RemoveSubchannel {
            target: channels[1].id.clone(),
        },
    );
    let mut declined = false;
    worker
        .drain(&live.plan, &queue, |write| match write {
            Write::Controls(_) => {
                assert!(!declined);
                declined = true;
                Err(DeliveryError::Rejected("level refused".into()))
            }
            Write::Routing(update) => {
                assert!(update.block_open);
                queue.deliver_routing_with(update, &Log::default(), |_, _| {
                    panic!("published after refusal")
                })
            }
            _ => panic!("unexpected write"),
        })
        .unwrap();
    assert!(declined);
    assert!(queue.take_notice().is_some());
    assert_eq!(queue.lock().audible_graph.as_ref().unwrap().strips.len(), 3);
}

#[test]
fn a_noop_or_retained_rack_cannot_confirm_retirement_or_restoration() {
    for reply in [Reply::Unchanged, Reply::Retained] {
        for restore in [false, true] {
            let (mut history, mut live, mut worker) = start();
            let queue = live.queue();
            let target = history.document().mixer_snapshot().channels[1].id.clone();
            commit(
                &mut history,
                &mut live,
                MixerEdit::RemoveSubchannel { target },
            );
            if restore {
                route(&live, &mut worker, None, Reply::Applied);
                history.travel(false).unwrap().unwrap();
                assert!(!live.commit(history.document(), history.live_change(true).unwrap()));
            }
            let before = queue.lock().audible_graph.clone();
            route(&live, &mut worker, None, reply);
            let state = queue.lock();
            assert_eq!(state.audible_graph, before);
            assert_eq!(
                state
                    .gate_owners
                    .as_ref()
                    .unwrap()
                    .retired_ordered_strip()
                    .is_some(),
                restore
            );
            assert!(state.cold_delivery_refusal.is_some());
        }
    }
}
