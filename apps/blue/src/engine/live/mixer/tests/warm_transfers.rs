//! Desktop coordination only. The host independently checks physical slots,
//! processor identity and the acknowledged native route image.
mod bound_gain;

use super::*;
use crate::history::ProjectHistory;

const DELAYS: &str = include_str!("../../../../../../../rust/fixtures/live-delay.blue");

fn start() -> (ProjectHistory, Live, MixerStartup) {
    start_profile(true)
}

fn start_profile(indexed: bool) -> (ProjectHistory, Live, MixerStartup) {
    let mut xml = DELAYS.to_owned();
    let after = xml.find("</effect>").unwrap() + "</effect>".len();
    xml.replace_range(after..xml.find("</effectsChain>").unwrap(), "");
    let mut doc = ProjectDocument::default();
    assert!(doc.load_xml(&xml, "delay.blue", "transfer").ok);
    let plan = Arc::new(doc.to_realtime_engine_plan().unwrap());
    let startup = if indexed {
        MixerStartup::prepare(&doc, &plan).unwrap()
    } else {
        let layout = doc.prepare_dynamic_mixer_routing(&plan).unwrap();
        MixerStartup::routed(&doc, &plan, layout, None)
            .unwrap()
            .unwrap()
    };
    let MixerStartup::Routing(layout, _, state) = &startup else {
        panic!("expected a routed startup")
    };
    let owners = layout.dynamic_owners().unwrap();
    assert_eq!(owners.supports_cold_placements(), indexed);
    if indexed {
        assert_eq!(
            owners.cold_placements(),
            &[(layout.initial().processors[0].key.clone(), 3, 0)]
        );
    } else {
        assert_eq!(owners.warm_placement(), Some((3, 0)));
    }
    let live = Live::new(plan, state.as_ref().clone());
    (ProjectHistory::new(doc), live, startup)
}

fn perform(history: &mut ProjectHistory, edit: MixerEdit) -> bool {
    let op = ProjectOperation::Mixer(history.document().mixer_patch(edit));
    history
        .perform(op, "Mixer edit", &[], None)
        .unwrap()
        .is_some()
}

fn transfer(target: &str, channel: &str, index: usize) -> MixerEdit {
    MixerEdit::MoveEntryTo {
        target: target.into(),
        channel: channel.into(),
        tap: MixerTap::Pre,
        index,
    }
}

fn pop(queue: &Queue) -> RoutingUpdate {
    let Some(Pending::Routing(update)) = queue.lock().pending.pop_front() else {
        panic!("expected a routed edit")
    };
    update
}

#[test]
fn transfer_history_orders_placement_only_edits_and_preserves_the_sounding_owner() {
    let (mut history, mut live, startup) = start();
    let queue = live.queue();
    queue.activate_mixer(&startup);
    let MixerStartup::Routing(layout, ..) = &startup else {
        unreachable!()
    };
    let key = &layout.initial().processors[0].key;
    let source = history.document().mixer_snapshot().channels[0].id.clone();
    let mut owners = layout.dynamic_owners().unwrap();
    let mut check = |history: &ProjectHistory, live: &mut Live, undo: bool, expected| {
        assert_eq!(history.live_change(undo), Some(LiveEdit::MixerStructure));
        assert!(!live.commit(history.document(), history.live_change(undo).unwrap()));
        assert_eq!(
            queue.lock().rack_queued.as_ref().unwrap().as_ref().unwrap(),
            layout.initial()
        );
        queue
            .deliver_routing_with(pop(&queue), &Log::default(), |mut candidate, _| {
                owners = candidate.resolve_dynamic(&owners, 256, 1024).unwrap();
                let (site, offset) = expected;
                assert_eq!(owners.cold_placements(), &[(key.clone(), site, offset)]);
                assert_eq!(candidate.effect(), layout.initial());
                gain_receipt(candidate.revision(), u64::from(candidate.revision()))
            })
            .unwrap();
        assert_eq!(queue.lock().audible_rack.as_ref(), Some(layout.initial()));
        assert!(queue.take_notice().is_none());
    };
    assert!(perform(&mut history, transfer(key, &source, 0)));
    check(&history, &mut live, false, (0, 0));
    assert!(history.dirty());
    assert!(!perform(&mut history, transfer(key, &source, 0)));
    assert!(queue.lock().pending.is_empty());
    history.travel(false).unwrap().unwrap();
    check(&history, &mut live, true, (3, 0));
    assert!(!history.dirty());
    history.travel(true).unwrap().unwrap();
    check(&history, &mut live, false, (0, 0));
    assert!(perform(&mut history, MixerEdit::AddSubchannel {}));
    check(&history, &mut live, false, (0, 0));
    let room = history.document().mixer_snapshot().channels[1].id.clone();
    assert!(perform(
        &mut history,
        MixerEdit::AddSend {
            channel: source.clone(),
            tap: MixerTap::Pre,
            destination: room.clone()
        }
    ));
    check(&history, &mut live, false, (0, 0));
    let before = routes(&queue, layout, history.document()).unwrap();
    assert!(perform(&mut history, transfer(key, &source, 2)));
    let after = routes(&queue, layout, history.document()).unwrap();
    assert_eq!(before.graph, after.graph);
    assert_eq!(before.rack, after.rack);
    assert!(!same_routes(&before, &after));
    check(&history, &mut live, false, (0, 1));
    assert!(perform(&mut history, transfer(key, &room, 0)));
    check(&history, &mut live, false, (4, 0));
    history.travel(false).unwrap().unwrap();
    check(&history, &mut live, true, (0, 1));
}

#[test]
fn refused_or_superseded_transfer_keeps_the_confirmed_rack_and_recovery_path() {
    for stale in [false, true] {
        let (mut history, mut live, startup) = start();
        let queue = live.queue();
        queue.activate_mixer(&startup);
        let [source, master] = history
            .document()
            .mixer_snapshot()
            .channels
            .try_into()
            .unwrap();
        let initial = queue.lock().audible_rack.clone();
        assert!(perform(
            &mut history,
            transfer(&master.post[0].id, &source.id, 0)
        ));
        assert!(!live.commit(history.document(), history.live_change(false).unwrap()));
        let update = pop(&queue);
        if stale {
            update
                .desired
                .store(history.document().revision() + 1, Ordering::Release);
        }
        queue
            .deliver_routing_with(update, &Log::default(), |candidate, _| {
                assert!(!stale);
                assert_eq!(
                    candidate.cold_placements(),
                    [(candidate.effect().processors[0].key.clone(), 0, 0)]
                );
                Err(DeliveryError::Rejected("transfer refused".into()))
            })
            .unwrap();
        assert_eq!(queue.take_notice().is_none(), stale);
        {
            let state = queue.lock();
            assert_eq!(state.audible_rack, initial);
            assert_eq!(
                state.gate_owners.as_ref().unwrap().cold_placements(),
                &[(master.post[0].id.clone(), 3, 0)],
                "a declined or stale transfer must leave the delay on Master Post"
            );
            assert!(
                state
                    .dynamic_controls
                    .as_deref()
                    .is_none_or(<[_]>::is_empty)
            );
        }
        history.travel(false).unwrap().unwrap();
        assert!(!live.commit(history.document(), history.live_change(true).unwrap()));
        queue
            .deliver_routing_with(pop(&queue), &Log::default(), |candidate, _| {
                assert_eq!(
                    candidate.cold_placements(),
                    [(master.post[0].id.clone(), 3, 0)]
                );
                Ok(None)
            })
            .unwrap();
        assert_eq!(queue.lock().audible_rack, initial);
        assert!(!history.dirty());
    }
}

#[test]
fn multi_effect_startup_and_capability_refusal_keep_the_existing_fixed_fallback() {
    let mut full = ProjectDocument::default();
    assert!(full.load_xml(DELAYS, "delay.blue", "full").ok);
    assert!(matches!(
        MixerStartup::prepare(&full, &full.to_realtime_engine_plan().unwrap()),
        Some(MixerStartup::Routing(layout, Some(_), _)) if layout.dynamic_owners().unwrap().cold_placements().len() == 3
    ));
    let (mut history, mut live, mut startup) = start();
    let queue = live.queue();
    let mut attempts = 0;
    startup
        .admit(
            &queue,
            &std::sync::atomic::AtomicBool::new(false),
            |image| {
                attempts += 1;
                match image {
                    MixerStartup::Routing(..) => {
                        Err(EngineError::UnsupportedCapability("no routing"))
                    }
                    MixerStartup::Effects(_) => Ok(()),
                }
            },
        )
        .unwrap();
    assert_eq!(attempts, 2);
    queue.activate_mixer(&startup);
    let [source, master] = history
        .document()
        .mixer_snapshot()
        .channels
        .try_into()
        .unwrap();
    assert!(perform(
        &mut history,
        transfer(&master.post[0].id, &source.id, 0)
    ));
    assert!(live.commit(history.document(), history.live_change(false).unwrap()));
    assert!(queue.take_notice().unwrap().contains("next Play"));
    assert!(queued_routes(&live).is_empty());
}

#[test]
fn selecting_the_transfer_profile_preserves_master_rack_edits() {
    let (mut history, mut live, startup) = start();
    let queue = live.queue();
    queue.activate_mixer(&startup);
    let master = history.document().mixer_snapshot().channels.pop().unwrap();
    let key = &master.post[0].id;
    for operation in [
        MixerEdit::SetEntryEnabled {
            target: key.clone(),
            enabled: false,
        },
        MixerEdit::SetEntryEnabled {
            target: key.clone(),
            enabled: true,
        },
        MixerEdit::AddEffect {
            channel: master.id.clone(),
            tap: MixerTap::Post,
            edits: vec![EffectEdit::Definition {
                name: "Gain".into(),
                inputs: 2,
                outputs: 2,
                modern: false,
                code: "aout1 = ain1 * 0.25\naout2 = ain2 * 0.5".into(),
                comments: String::new(),
            }],
        },
        MixerEdit::RemoveEntry {
            target: key.clone(),
        },
    ] {
        assert!(perform(&mut history, operation));
        let expected = history.document().live_master_rack().unwrap();
        assert!(!live.commit(history.document(), history.live_change(false).unwrap()));
        queue
            .deliver_routing_with(pop(&queue), &Log::default(), |candidate, _| {
                assert!(candidate.warm_transfer().is_none());
                assert!(!candidate.retain_effect());
                assert_eq!(candidate.effect(), &expected);
                gain_receipt(candidate.revision(), u64::from(candidate.revision()))
            })
            .unwrap();
        assert_eq!(queue.lock().audible_rack.as_ref(), Some(&expected));
        assert!(queue.take_notice().is_none());
    }
}

#[test]
fn transferred_bypass_and_history_keep_the_confirmed_owner_without_replay_notices() {
    let (mut history, mut live, startup) = start();
    let queue = live.queue();
    queue.activate_mixer(&startup);
    let [source, master] = history
        .document()
        .mixer_snapshot()
        .channels
        .try_into()
        .unwrap();
    let key = &master.post[0].id;
    assert!(perform(&mut history, transfer(key, &source.id, 0)));
    for step in 0..4 {
        let enabled = step % 2 == 0;
        if step == 1 {
            assert!(perform(
                &mut history,
                MixerEdit::SetEntryEnabled {
                    target: key.clone(),
                    enabled
                }
            ));
        } else if step > 1 {
            history.travel(step == 3).unwrap().unwrap();
        }
        let kind = history.live_change(step == 2).unwrap();
        if step > 0 {
            assert_eq!(kind, LiveEdit::Bypass);
        }
        assert!(!live.commit(history.document(), kind));
        assert!(
            queue.take_notice().is_none(),
            "unexpected replay notice at step {step}"
        );
        queue
            .deliver_routing_with(pop(&queue), &Log::default(), |candidate, _| {
                assert_eq!(
                    candidate.cold_placements(),
                    [(candidate.effect().processors[0].key.clone(), 0, 0)]
                );
                assert!(!candidate.retain_effect());
                assert_eq!(candidate.effect().processors[0].enabled, enabled);
                gain_receipt(candidate.revision(), u64::from(candidate.revision()))
            })
            .unwrap();
        assert!(queue.take_notice().is_none());
        let state = queue.lock();
        let owner = &state.audible_rack.as_ref().unwrap().processors[0];
        assert_eq!(&owner.key, key);
        assert_eq!(owner.enabled, enabled);
    }
}

#[test]
fn blocked_bypass_cannot_ride_an_unrelated_subchannel_undo() {
    for fold_gates in [false, true] {
        check_declined_bypass(fold_gates, true);
        check_declined_bypass(fold_gates, false);
    }
}

fn check_declined_bypass(fold_gates: bool, indexed: bool) {
    let (mut history, mut live, startup) = start_profile(indexed);
    let queue = live.queue();
    queue.activate_mixer(&startup);
    let [source, master] = history
        .document()
        .mixer_snapshot()
        .channels
        .try_into()
        .unwrap();
    let key = &master.post[0].id;
    assert!(perform(&mut history, transfer(key, &source.id, 0)));
    assert!(!live.commit(history.document(), history.live_change(false).unwrap()));
    queue
        .deliver_routing_with(pop(&queue), &Log::default(), |candidate, _| {
            gain_receipt(candidate.revision(), 1)
        })
        .unwrap();
    assert!(perform(
        &mut history,
        MixerEdit::SetEntryEnabled {
            target: key.clone(),
            enabled: false,
        }
    ));
    assert!(perform(&mut history, MixerEdit::AddSubchannel {}));
    for blocked in [true, false] {
        if !blocked {
            history.travel(false).unwrap().unwrap();
        }
        assert!(!live.commit(history.document(), history.live_change(!blocked).unwrap()));
        let mut update = pop(&queue);
        update.block_open = blocked;
        update.gate = blocked && fold_gates;
        let mut sent_gate = false;
        let owners = queue.lock().gate_owners.clone().unwrap();
        queue
            .deliver_routing_with(update, &Log::default(), |mut candidate, _| {
                assert!(blocked && fold_gates && candidate.gates_only());
                sent_gate = true;
                // Indexed bypass changes the insert image. While pending,
                // the host allows only an actual gate closure, never a no-op.
                let resolved = candidate.resolve_dynamic(&owners, 256, 1024);
                assert_eq!(resolved.is_err(), indexed);
                resolved.map_err(|e| DeliveryError::InvalidInput(e.to_string()))?;
                Ok(None)
            })
            .unwrap();
        assert_eq!(sent_gate, blocked && fold_gates);
        assert_eq!(queue.lock().cold_delivery_refusal.is_some(), indexed);
        assert_eq!(queue.lock().blocked_warm_switch, !indexed);
        assert!(queue.lock().gate_owners.is_some());
        assert!(queue.take_notice().is_some());
        assert!(queue.lock().audible_rack.as_ref().unwrap().processors[0].enabled);
    }
    history.travel(false).unwrap().unwrap();
    assert!(!live.commit(history.document(), history.live_change(true).unwrap()));
    let owners = queue.lock().gate_owners.clone().unwrap();
    let mut restored = false;
    queue
        .deliver_routing_with(pop(&queue), &Log::default(), |mut candidate, _| {
            assert!(candidate.effect().processors[0].enabled);
            assert!(!candidate.gates_only());
            candidate.resolve_dynamic(&owners, 256, 1024).unwrap();
            restored = true;
            Ok(None)
        })
        .unwrap();
    assert!(restored);
    assert!(queue.lock().cold_delivery_refusal.is_none());
    assert!(!queue.lock().blocked_warm_switch);
    history.travel(true).unwrap().unwrap();
    assert!(!live.commit(history.document(), history.live_change(false).unwrap()));
    queue
        .deliver_routing_with(pop(&queue), &Log::default(), |candidate, _| {
            assert!(!candidate.effect().processors[0].enabled);
            gain_receipt(candidate.revision(), 2)
        })
        .unwrap();
    assert!(!queue.lock().audible_rack.as_ref().unwrap().processors[0].enabled);
}

#[test]
fn removing_an_incompatible_sibling_does_not_retry_a_declined_bypass() {
    check_sibling_removal(false, true);
    check_sibling_removal(false, false);
}

#[test]
fn a_later_refusal_cannot_release_an_earlier_queued_bypass() {
    check_sibling_removal(true, true);
    check_sibling_removal(true, false);
}

fn check_sibling_removal(overlap: bool, indexed: bool) {
    let (mut history, mut live, startup) = start_profile(indexed);
    let queue = live.queue();
    queue.activate_mixer(&startup);
    let [source, master] = history
        .document()
        .mixer_snapshot()
        .channels
        .try_into()
        .unwrap();
    let key = &master.post[0].id;
    assert!(perform(&mut history, transfer(key, &source.id, 0)));
    assert!(!live.commit(history.document(), history.live_change(false).unwrap()));
    queue
        .deliver_routing_with(pop(&queue), &Log::default(), |c, _| {
            gain_receipt(c.revision(), 1)
        })
        .unwrap();
    let switch = |enabled| MixerEdit::SetEntryEnabled {
        target: key.clone(),
        enabled,
    };
    let add_sibling = || MixerEdit::AddEffect {
        channel: master.id.clone(),
        tap: MixerTap::Post,
        edits: vec![],
    };
    for operation in [add_sibling(), switch(false)] {
        assert!(perform(&mut history, operation));
        assert!(live.commit(history.document(), history.live_change(false).unwrap()));
        assert!(queue.take_notice().is_some());
        assert!(queue.lock().pending.is_empty());
    }
    let sibling = history.document().mixer_snapshot().channels[1].post[0]
        .id
        .clone();
    assert!(perform(
        &mut history,
        MixerEdit::RemoveEntry { target: sibling }
    ));
    live.commit(history.document(), history.live_change(false).unwrap());
    if overlap {
        for operation in [add_sibling(), switch(true)] {
            assert!(perform(&mut history, operation));
            assert!(live.commit(history.document(), history.live_change(false).unwrap()));
            assert!(queue.take_notice().is_some());
        }
    }
    queue
        .deliver_routing_with(pop(&queue), &Log::default(), |_, _| {
            panic!("retried declined bypass")
        })
        .unwrap();
    assert!(queue.take_notice().unwrap().contains("Restore"));
    assert!(queue.lock().audible_rack.as_ref().unwrap().processors[0].enabled);
    if overlap {
        assert_eq!(
            queue.lock().declined_bypasses.get(key),
            Some(&(history.document().revision(), true))
        );
        return;
    }
    for muted in [true, false] {
        assert!(perform(
            &mut history,
            MixerEdit::SetChannelGates {
                target: master.id.clone(),
                muted: Some(muted),
                solo: None
            }
        ));
        assert!(!live.commit(history.document(), history.live_change(false).unwrap()));
        let owners = queue.lock().gate_owners.clone().unwrap();
        let mut sent = false;
        queue
            .deliver_routing_with(pop(&queue), &Log::default(), |mut c, _| {
                assert!(c.gates_only());
                sent = true;
                let resolved = c.resolve_dynamic(&owners, 256, 1024);
                assert_eq!(resolved.is_err(), indexed && !muted);
                resolved.map_err(|e| DeliveryError::InvalidInput(e.to_string()))?;
                gain_receipt(c.revision(), u64::from(c.revision()))
            })
            .unwrap();
        assert!(sent);
        assert!(queue.lock().declined_bypasses.contains_key(key));
        assert_eq!(
            queue
                .lock()
                .audible_graph
                .as_ref()
                .unwrap()
                .strips
                .last()
                .unwrap()
                .gate,
            if muted || indexed { 0. } else { 1. }
        );
        assert_eq!(queue.take_notice().is_some(), indexed && !muted);
    }
    // Both barriers capture the refusal. The first full receipt must
    // release the explicit retry already waiting behind the restoration.
    for enabled in [true, false] {
        assert!(perform(&mut history, switch(enabled)));
        assert!(!live.commit(history.document(), history.live_change(false).unwrap()));
    }
    for enabled in [true, false] {
        let mut sent = false;
        let owners = queue.lock().gate_owners.clone().unwrap();
        queue
            .deliver_routing_with(pop(&queue), &Log::default(), |mut c, _| {
                sent = true;
                assert!(!c.gates_only());
                assert_eq!(c.effect().processors[0].enabled, enabled);
                c.resolve_dynamic(&owners, 256, 1024).unwrap();
                assert_eq!(c.graph().strips.last().unwrap().gate, 1.);
                // The indexed path still owes the previously blocked unmute.
                if enabled && !indexed {
                    Ok(None)
                } else {
                    gain_receipt(c.revision(), u64::from(c.revision()))
                }
            })
            .unwrap();
        assert!(sent);
        assert!(queue.lock().declined_bypasses.is_empty());
        assert!(queue.lock().cold_delivery_refusal.is_none());
        assert_eq!(
            queue.lock().audible_rack.as_ref().unwrap().processors[0].enabled,
            enabled
        );
        assert_eq!(
            queue
                .lock()
                .audible_graph
                .as_ref()
                .unwrap()
                .strips
                .last()
                .unwrap()
                .gate,
            1.
        );
    }
}

#[test]
fn a_refused_switch_allows_restoring_the_confirmed_delay() {
    for delayed in [false, true] {
        check_switch_receipt(delayed, false);
    }
}

#[test]
fn a_delayed_switch_before_a_safety_mute_cannot_authorize_a_declined_restore() {
    check_switch_receipt(true, true);
}

fn check_switch_receipt(delayed: bool, applied: bool) {
    let (mut history, mut live, startup) = start();
    let queue = live.queue();
    queue.activate_mixer(&startup);
    let [source, master] = history
        .document()
        .mixer_snapshot()
        .channels
        .try_into()
        .unwrap();
    let key = &master.post[0].id;
    let switch = |enabled| MixerEdit::SetEntryEnabled {
        target: key.clone(),
        enabled,
    };
    let mut commit = |edit| {
        assert!(perform(&mut history, edit));
        live.commit(history.document(), history.live_change(false).unwrap())
    };
    assert!(!commit(transfer(key, &source.id, 0)));
    queue
        .deliver_routing_with(pop(&queue), &Log::default(), |c, _| {
            gain_receipt(c.revision(), 1)
        })
        .unwrap();
    assert!(!commit(switch(false)));
    let deliver_off = || {
        let mut update = pop(&queue);
        update.block_open = !applied;
        queue
            .deliver_routing_with(update, &Log::default(), |c, _| {
                assert!(applied && !c.effect().processors[0].enabled);
                gain_receipt(c.revision(), 2)
            })
            .unwrap();
        assert_eq!(queue.take_notice().is_some(), !applied);
    };
    if !delayed {
        deliver_off();
    }
    assert!(commit(MixerEdit::AddEffect {
        channel: master.id.clone(),
        tap: MixerTap::Post,
        edits: vec![],
    }));
    assert!(queue.take_notice().is_some());
    if applied {
        assert!(!commit(MixerEdit::SetChannelGates {
            target: master.id.clone(),
            muted: Some(true),
            solo: None,
        }));
    }
    assert!(commit(switch(true)));
    assert!(queue.take_notice().is_some());
    let sibling = history.document().mixer_snapshot().channels[1].post[0]
        .id
        .clone();
    assert!(perform(
        &mut history,
        MixerEdit::RemoveEntry { target: sibling }
    ));
    live.commit(history.document(), history.live_change(false).unwrap());
    // Separate any project deferral from delivery notices.
    let _ = queue.take_notice();
    if delayed {
        deliver_off();
    }
    if applied {
        queue
            .deliver_routing_with(pop(&queue), &Log::default(), |c, _| {
                assert!(c.gates_only());
                gain_receipt(c.revision(), 3)
            })
            .unwrap();
    }
    let mut restored = false;
    queue
        .deliver_routing_with(pop(&queue), &Log::default(), |c, _| {
            assert!(!applied && c.effect().processors[0].enabled);
            restored = true;
            Ok(None)
        })
        .unwrap();
    assert_eq!(restored, !applied);
    assert_eq!(
        queue.lock().audible_rack.as_ref().unwrap().processors[0].enabled,
        !applied
    );
    if applied {
        assert!(queue.take_notice().unwrap().contains("Restore"));
    } else {
        assert!(queue.lock().cold_delivery_refusal.is_none());
        assert!(queue.lock().declined_bypasses.is_empty());
    }
}
