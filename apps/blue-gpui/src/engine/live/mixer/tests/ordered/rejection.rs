//! Keep a refused saved Send out of a later ordinary Score routing image.
use super::*;

fn two_sends(disabled: bool) -> (ProjectHistory, Live) {
    let mut doc = saved_subchannels(true);
    let [source, _, hall, _] = doc.mixer_snapshot().channels.try_into().unwrap();
    edit(
        &mut doc,
        MixerEdit::AddSend {
            channel: source.id,
            tap: MixerTap::Pre,
            destination: hall.id,
        },
    );
    if disabled {
        let target = doc.mixer_snapshot().channels[0].pre[0].id.clone();
        edit(
            &mut doc,
            MixerEdit::SetEntryEnabled {
                target,
                enabled: false,
            },
        );
    }
    let xml = doc.project().unwrap().checked_save_xml().unwrap();
    let mut saved = ProjectDocument::default();
    assert!(saved.load_xml(&xml, "sends.blue", "sends").ok);
    let plan = Arc::new(saved.to_realtime_engine_plan().unwrap());
    let startup = MixerStartup::prepare(&saved, &plan).unwrap();
    let MixerStartup::Routing(layout, _, state) = &startup else {
        panic!("expected ordered Score admission")
    };
    assert!(layout.dynamic_owners().unwrap().supports_cold_placements());
    let live = Live::new(plan, state.as_ref().clone());
    live.queue().activate_mixer(&startup);
    (ProjectHistory::new(saved), live)
}

fn next(queue: &Queue) -> RoutingUpdate {
    let Some(Pending::Routing(update)) = queue.lock().pending.pop_front() else {
        panic!("expected a routing update");
    };
    update
}

#[test]
fn a_sibling_cannot_publish_a_refused_saved_send_and_undo_allows_correction() {
    enum Change {
        Amount,
        Retarget,
        Enable,
        Move,
    }
    for change in [
        Change::Amount,
        Change::Retarget,
        Change::Enable,
        Change::Move,
    ] {
        let (mut history, mut live) = two_sends(matches!(change, Change::Enable));
        let queue = live.queue();
        let [source, room, _, _] = history
            .document()
            .mixer_snapshot()
            .channels
            .try_into()
            .unwrap();
        let target = source.pre[0].id.clone();
        let original = queue.lock().audible_graph.clone().unwrap();
        assert_eq!(original.sends.len(), 4);
        assert_eq!(original.strips[1].output, original.strips[3].slot);
        assert_eq!(original.strips[2].output, original.strips[3].slot);
        let action = match change {
            Change::Amount => MixerEdit::SetSendAmount {
                target: target.clone(),
                amount: 0.875,
            },
            Change::Retarget => MixerEdit::SetSendDestination {
                target: target.clone(),
                destination: room.id,
            },
            Change::Enable => MixerEdit::SetEntryEnabled {
                target: target.clone(),
                enabled: true,
            },
            Change::Move => MixerEdit::MoveEntry {
                target: target.clone(),
                tap: MixerTap::Post,
                index: 0,
            },
        };
        commit(&mut history, &mut live, action);
        let refused = next(&queue);
        // A sibling can already be waiting when the host refuses the first write.
        commit(
            &mut history,
            &mut live,
            MixerEdit::SetSendAmount {
                target: source.post[0].id.clone(),
                amount: 0.625,
            },
        );
        queue
            .deliver_routing_with(refused, &Log::default(), |candidate, _| {
                assert_ne!(candidate.graph(), &original);
                Err(DeliveryError::Rejected("declined saved Send".into()))
            })
            .unwrap();
        assert!(queue.take_notice().unwrap().contains("declined saved Send"));
        // Defer the whole revision until the user restores the confirmed image.
        for undo in [false, true] {
            if undo {
                history.travel(false).unwrap().unwrap();
                assert!(!live.commit(history.document(), history.live_change(true).unwrap()));
            }
            queue
                .deliver_routing_with(next(&queue), &Log::default(), |_, _| {
                    panic!("a later revision retried the rejected Send")
                })
                .unwrap();
            assert!(queue.take_notice().is_some());
            assert_eq!(queue.lock().audible_graph.as_ref(), Some(&original));
        }
        history.travel(false).unwrap().unwrap();
        assert!(!history.dirty());
        assert!(!live.commit(history.document(), history.live_change(true).unwrap()));
        assert_eq!(dispatch(&queue, true), original);
        refresh_confirmed_controls(&queue);
        commit(
            &mut history,
            &mut live,
            MixerEdit::SetSendAmount {
                target,
                amount: 0.375,
            },
        );
        let corrected = dispatch(&queue, false);
        assert_eq!(corrected.sends[0].amount, 0.375);
        assert_eq!(corrected.sends[1..], original.sends[1..]);
        assert_eq!(queue.take_notice(), None);
    }
}

// dispatch() exercises deliver_routing_with. Model the subsequent handle
// refresh from deliver_routing only after a full, confirmed restoration.
fn refresh_confirmed_controls(queue: &Queue) {
    let mut state = queue.lock();
    let targets = state.gate_owners.as_ref().unwrap().controls().to_vec();
    state.dynamic_lanes.refresh(false, true, targets);
}

fn mixed_paste(trim_enabled: bool) -> (ProjectHistory, Live) {
    use blue_data::project::MixerEntryTransfer;

    let doc = saved(true);
    let [source, _, master] = doc.mixer_snapshot().channels.try_into().unwrap();
    // Capture a disabled transfer without changing the already sounding source.
    let mut copy = doc.clone();
    if !trim_enabled {
        edit(
            &mut copy,
            MixerEdit::SetEntryEnabled {
                target: source.post[0].id.clone(),
                enabled: false,
            },
        );
    }
    let action = MixerEdit::PasteChainEntries {
        channel: source.id,
        tap: MixerTap::Post,
        after: Some(source.post[0].id.clone()),
        entries: vec![
            MixerEntryTransfer::Effect {
                effect: doc.copy_effect(&master.post[0].id).unwrap(),
            },
            MixerEntryTransfer::Send {
                send: doc.copy_send(&source.post[1].id).unwrap(),
            },
            MixerEntryTransfer::Effect {
                effect: copy.copy_effect(&source.post[0].id).unwrap(),
            },
        ],
    };
    let plan = Arc::new(doc.to_realtime_engine_plan().unwrap());
    let startup = MixerStartup::prepare(&doc, &plan).unwrap();
    let MixerStartup::Routing(_, None, state) = &startup else {
        panic!("expected ordered Score")
    };
    let mut live = Live::new(plan, state.as_ref().clone());
    live.queue().activate_mixer(&startup);
    let mut history = ProjectHistory::new(doc);
    commit(&mut history, &mut live, action);
    (history, live)
}

#[test]
fn mixed_paste_and_undo_require_the_entire_rack_and_send_receipt() {
    #[derive(Clone, Copy)]
    enum Reply {
        Noop,
        Retained,
        Stale,
    }
    for undo in [false, true] {
        for reply in [Reply::Noop, Reply::Retained, Reply::Stale] {
            let (mut history, mut live) = mixed_paste(true);
            let queue = live.queue();
            if undo {
                let graph = dispatch(&queue, false);
                assert_eq!(graph.chains[1], [1025, 1024]);
                let [source, _, master] = history
                    .document()
                    .mixer_snapshot()
                    .channels
                    .try_into()
                    .unwrap();
                confirmed(
                    &queue,
                    &[
                        (source.post[0].id.clone(), 1, 0),
                        (source.post[1].id.clone(), 1, 0),
                        (source.post[3].id.clone(), 1, 1),
                        (master.post[0].id.clone(), 5, 0),
                    ],
                );
                history.travel(false).unwrap().unwrap();
                assert!(!live.commit(history.document(), history.live_change(true).unwrap()));
            }
            let owners = queue.lock().gate_owners.clone().unwrap();
            let before = queue.lock().audible_graph.clone();
            let update = next(&queue);
            assert!(update.changes_topology());
            let mut sent = false;
            let result = queue.deliver_routing_with(update, &Log::default(), |mut proposal, _| {
                sent = true;
                assert!(!proposal.gates_only());
                assert!(!proposal.retain_effect());
                let next = proposal.resolve_dynamic(&owners, 256, 1024).unwrap();
                assert_eq!(next.cold_placements().len(), if undo { 2 } else { 4 });
                assert_eq!(proposal.graph().sends.len(), if undo { 1 } else { 2 });
                let revision = proposal.revision();
                match reply {
                    Reply::Noop => Ok(None),
                    Reply::Retained => {
                        let mut applied = gain_receipt(revision, 1)?.unwrap();
                        applied.retained_rack = true;
                        Ok(Some(applied))
                    }
                    Reply::Stale => gain_receipt(revision - 1, 1),
                }
            });
            assert!(sent);
            assert_eq!(queue.lock().audible_graph, before);
            confirmed(&queue, owners.cold_placements());
            assert!(matches!(result, Err(DeliveryError::Unresolved(_))));
        }
    }
}

#[test]
fn queued_sibling_cannot_replay_a_declined_mixed_paste() {
    let (mut history, mut live) = mixed_paste(true);
    let queue = live.queue();
    let original = queue.lock().audible_graph.clone().unwrap();
    let owners = queue.lock().gate_owners.clone().unwrap();
    let paste = next(&queue);
    let target = history.document().mixer_snapshot().channels[0].post[4]
        .id
        .clone();
    commit(
        &mut history,
        &mut live,
        MixerEdit::SetSendAmount {
            target,
            amount: 0.625,
        },
    );
    queue
        .deliver_routing_with(paste, &Log::default(), |_, _| {
            Err(DeliveryError::Rejected("second processor declined".into()))
        })
        .unwrap();
    assert!(
        queue
            .take_notice()
            .unwrap()
            .contains("second processor declined")
    );
    for _ in 0..2 {
        queue
            .deliver_routing_with(next(&queue), &Log::default(), |_, _| {
                panic!("retried the refused group")
            })
            .unwrap();
        assert_eq!(queue.lock().audible_graph.as_ref(), Some(&original));
        confirmed(&queue, owners.cold_placements());
        history.travel(false).unwrap().unwrap();
        assert!(!live.commit(history.document(), history.live_change(true).unwrap()));
    }
    assert!(!history.dirty());
    assert_eq!(dispatch(&queue, true), original);
    assert!(queue.lock().cold_delivery_refusal.is_none());
    refresh_confirmed_controls(&queue);
    history.travel(true).unwrap().unwrap();
    assert!(!live.commit(history.document(), history.live_change(false).unwrap()));
    let accepted = dispatch(&queue, false);
    assert_eq!(accepted.chains[1], [1025, 1024]);
    assert_eq!(accepted.sends[1], original.sends[0]);
    assert_eq!(
        queue.lock().audible_rack.as_ref().unwrap().processors.len(),
        4
    );
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Trim {
    Sounding,
    Bypassed,
    NeverInstalled,
}

fn check_trim_move(trim: Trim, tap: MixerTap, index: usize, retained: bool) {
    let installed = trim != Trim::NeverInstalled;
    let (mut history, mut live) = mixed_paste(installed);
    let queue = live.queue();
    let graph = dispatch(&queue, false);
    let target = history.document().mixer_snapshot().channels[0].post[3]
        .id
        .clone();
    if trim == Trim::Bypassed {
        commit(
            &mut history,
            &mut live,
            MixerEdit::SetEntryEnabled {
                target: target.clone(),
                enabled: false,
            },
        );
        assert_eq!(dispatch(&queue, false), graph);
    }
    let owners = queue.lock().gate_owners.clone().unwrap();
    let rack = queue.lock().audible_rack.clone().unwrap();
    assert_eq!(
        rack.processors
            .iter()
            .find(|p| p.key == target)
            .map(|p| p.enabled),
        installed.then_some(trim == Trim::Sounding)
    );
    assert_eq!(owners.cold_placements()[2], (target.clone(), 1, 1));
    commit(
        &mut history,
        &mut live,
        MixerEdit::MoveEntry {
            target: target.clone(),
            tap,
            index,
        },
    );
    let mut sent = false;
    let expected = (target, usize::from(tap == MixerTap::Post), 0);
    let result = queue.deliver_routing_with(next(&queue), &Log::default(), |mut proposal, _| {
        sent = true;
        let moved = proposal.resolve_dynamic(&owners, 256, 1024).unwrap();
        assert_eq!(proposal.graph(), &graph);
        assert!(moved.cold_placements().contains(&expected));
        if retained {
            let mut applied = gain_receipt(proposal.revision(), 3)?.unwrap();
            applied.retained_rack = true;
            Ok(Some(applied))
        } else {
            Ok(None)
        }
    });
    assert!(sent);
    assert_eq!(queue.lock().audible_graph.as_ref(), Some(&graph));
    assert_eq!(queue.lock().audible_rack.as_ref(), Some(&rack));
    let state = queue.lock();
    let placements = state.gate_owners.as_ref().unwrap().cold_placements();
    if installed {
        assert!(matches!(result, Err(DeliveryError::Unresolved(_))));
        assert_eq!(placements, owners.cold_placements());
    } else {
        result.unwrap();
        assert!(placements.contains(&expected));
        assert!(state.cold_delivery_refusal.is_none());
    }
}

#[test]
fn moving_the_pasted_trim_ahead_of_the_first_send_requires_an_audible_receipt() {
    // Both moves change what the first Send hears. The Post move even
    // preserves processor order.
    for retained in [false, true] {
        check_trim_move(Trim::Sounding, MixerTap::Pre, 0, retained);
        check_trim_move(Trim::Sounding, MixerTap::Post, 2, retained);
    }
}

#[test]
fn moving_a_bypassed_installed_trim_still_changes_the_wire_row() {
    for retained in [false, true] {
        check_trim_move(Trim::Bypassed, MixerTap::Post, 2, retained);
    }
}

#[test]
fn moving_a_never_installed_trim_only_updates_the_authored_placement() {
    check_trim_move(Trim::NeverInstalled, MixerTap::Post, 2, false);
}
