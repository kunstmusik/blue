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
        // Simulate the worker's successful, current full-graph handle refresh.
        {
            let mut state = queue.lock();
            let targets = state.gate_owners.as_ref().unwrap().controls().to_vec();
            state.dynamic_lanes.refresh(false, true, targets);
        }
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
