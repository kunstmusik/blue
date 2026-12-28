//! One disjoint paste can sound while the complete dependent chain waits.
use super::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Response {
    Full,
    Early,
    BeforeBarrier,
    ChangedSendSite,
    Refuse,
    Stale,
    Missing,
    Retained,
    WrongSlot,
    LostOwner,
    Mute,
    DisableSend,
    Retired,
}

#[test]
fn the_independent_effect_survives_both_resolutions_in_receipt_order() {
    run(Response::Full, true);
    run(Response::Full, false);
}

#[test]
fn an_unconfirmed_independent_effect_cannot_authorize_the_waiting_group() {
    for response in [
        Response::Early,
        Response::BeforeBarrier,
        Response::Refuse,
        Response::Stale,
        Response::Missing,
        Response::Retained,
        Response::WrongSlot,
        Response::LostOwner,
        Response::Retired,
    ] {
        run(response, true);
        run(response, false);
    }
}

#[test]
fn safety_edits_close_the_confirmed_graph_and_invalidate_the_waiting_group() {
    run(Response::Mute, true);
    run(Response::DisableSend, false);
    run(Response::ChangedSendSite, false);
}

fn run(response: Response, correction: bool) {
    let mut doc = saved(true);
    let [source, room, master] = doc.mixer_snapshot().channels.try_into().unwrap();
    let definition = |name: &str, code: &str| {
        vec![EffectEdit::Definition {
            name: name.into(),
            inputs: 2,
            outputs: 2,
            modern: true,
            code: code.into(),
            comments: String::new(),
        }]
    };
    edit(
        &mut doc,
        MixerEdit::AddEffect {
            channel: room.id.clone(),
            tap: MixerTap::Pre,
            edits: definition("Side trim", "aout1 = ain1 * 0.25\naout2 = ain2 * 0.5"),
        },
    );
    let last = master.post[0].id.clone();
    edit(
        &mut doc,
        MixerEdit::EditEffect {
            target: last.clone(),
            edits: definition("Delay", "aout1 delay ain1, .005\naout2 delay ain2, .005"),
        },
    );
    let a = source.post[0].id.clone();
    let c = doc.mixer_snapshot().channels[1].pre[0].id.clone();
    // A blank project effect is valid to save, but has no ordered processor.
    let mut copy = doc.clone();
    edit(
        &mut copy,
        MixerEdit::AddEffect {
            channel: source.id.clone(),
            tap: MixerTap::Pre,
            edits: vec![],
        },
    );
    let blank = copy.mixer_snapshot().channels[0].pre[0].id.clone();
    let unavailable = copy.copy_effect(&blank).unwrap();
    let group = [&last, &a].map(|key| MixerEntryTransfer::Effect {
        effect: copy.copy_effect(key).unwrap(),
    });

    // Pre is unchanged by the waiting Post edits. Only this Send still
    // has the exact predecessors the engine confirmed.
    if response == Response::DisableSend {
        edit(
            &mut doc,
            MixerEdit::AddSend {
                channel: source.id.clone(),
                tap: MixerTap::Pre,
                destination: room.id,
            },
        );
    }
    let plan = Arc::new(doc.to_realtime_engine_plan().unwrap());
    let startup = MixerStartup::prepare(&doc, &plan).unwrap();
    let MixerStartup::Routing(layout, None, state) = &startup else {
        panic!("expected ordered Score admission")
    };
    let mut live = Live::new(plan, state.as_ref().clone());
    let queue = live.queue();
    queue.activate_mixer(&startup);
    let mut history = ProjectHistory::new(doc);
    perform(
        &mut history,
        MixerEdit::PasteEffect {
            channel: source.id.clone(),
            tap: MixerTap::Post,
            after: Some(a.clone()),
            effect: unavailable,
        },
    );
    assert!(live.commit(history.document(), history.live_change(false).unwrap()));
    assert!(queue.take_notice().unwrap().contains("next Play"));
    assert!(queue.lock().pending.is_empty());
    let insertion = history.document().revision();
    let x = history.document().mixer_snapshot().channels[0].post[1]
        .id
        .clone();
    perform(
        &mut history,
        MixerEdit::MoveEntryTo {
            target: c.clone(),
            channel: source.id.clone(),
            tap: MixerTap::Post,
            index: 1,
        },
    );
    assert!(live.commit(history.document(), history.live_change(false).unwrap()));
    assert!(queue.take_notice().unwrap().contains("next Play"));
    assert!(queue.lock().pending.is_empty());

    perform(
        &mut history,
        MixerEdit::PasteChainEntries {
            channel: source.id.clone(),
            tap: MixerTap::Post,
            after: Some(a.clone()),
            entries: group.into(),
        },
    );
    assert!(live.commit(history.document(), history.live_change(false).unwrap()));
    assert!(queue.take_notice().unwrap().contains("next Play"));
    assert!(queue.lock().pending.is_empty());

    let home = [(a.clone(), 1, 0), (c.clone(), 2, 0), (last.clone(), 5, 0)];
    let trim = history.document().copy_effect(&a).unwrap();
    perform(
        &mut history,
        MixerEdit::PasteEffect {
            channel: master.id,
            tap: MixerTap::Pre,
            after: None,
            effect: trim,
        },
    );
    let before = history.document().mixer_snapshot();
    let i = before.channels[2].pre[0].id.clone();
    let independent = (i.clone(), 4, 0);
    let mut sounding = home.to_vec();
    sounding.insert(2, independent.clone());
    let observed = history.document().revision();
    let xml = history
        .document()
        .project()
        .unwrap()
        .checked_save_xml()
        .unwrap();
    assert!(live.commit(history.document(), history.live_change(false).unwrap()));
    assert_eq!(live.revision, observed);
    // Leave the insert deferral unpolled through the first receipt.
    assert!(
        queue
            .lock()
            .notice
            .as_deref()
            .unwrap()
            .contains("next Play")
    );
    assert_eq!(queue.lock().blocked_cold_inserts, Some(observed));
    assert_eq!(
        history
            .document()
            .project()
            .unwrap()
            .checked_save_xml()
            .unwrap(),
        xml
    );
    assert_eq!(history.position().cursor, 4);
    confirmed(&queue, &home);
    let Some(Pending::Routing(update)) = queue.lock().pending.pop_front() else {
        panic!("missing independent effect")
    };
    assert!(queue.lock().pending.is_empty());
    assert!(Arc::ptr_eq(layout, &update.layout));
    let stage = update.dependency.clone().unwrap();
    let owners = queue.lock().gate_owners.clone().unwrap();
    if response == Response::Retired {
        queue.finish_pass().unwrap();
    }
    let resolve = |history: &mut ProjectHistory, live: &mut Live| {
        let edit = if correction {
            MixerEdit::EditEffect {
                target: x.clone(),
                edits: definition(
                    "Corrected trim",
                    "aout1 = ain1 * 0.75\naout2 = ain2 * 0.625",
                ),
            }
        } else {
            MixerEdit::RemoveEntry { target: x.clone() }
        };
        perform(history, edit);
        live.commit(history.document(), history.live_change(false).unwrap())
    };
    if response == Response::Early {
        assert!(resolve(&mut history, &mut live));
        assert!(queue.take_notice().unwrap().contains("next Play"));
    }
    let log = Log::default();
    let mut called = false;
    let result = queue.deliver_routing_with(update, &log, |mut candidate, desired| {
        called = true;
        assert_eq!(candidate.revision(), insertion);
        let next = candidate.resolve_dynamic(&owners, 256, 1024).unwrap();
        assert_eq!(next.cold_placements(), sounding);
        match response {
            Response::Early | Response::Retired => panic!("sent cancelled paste"),
            Response::Refuse => return Err(DeliveryError::Rejected("declined paste".into())),
            Response::Stale => desired.store(0, Ordering::Release),
            Response::Missing => return Ok(None),
            _ => {}
        }
        let mut receipt = gain_receipt(insertion, 1)?.unwrap();
        receipt.retained_rack = response == Response::Retained;
        if response == Response::WrongSlot {
            receipt.revision = observed;
        }
        Ok(Some(receipt))
    });
    if matches!(
        response,
        Response::Missing | Response::Retained | Response::WrongSlot
    ) {
        assert!(matches!(result, Err(DeliveryError::Unresolved(_))));
        confirmed(&queue, &home);
    } else {
        result.unwrap();
    }
    if response == Response::Retired {
        assert!(!called);
        return;
    }
    assert_eq!(called, response != Response::Early);
    if response == Response::BeforeBarrier {
        assert!(queue.lock().dynamic_pending);
        assert!(resolve(&mut history, &mut live));
        assert!(queue.lock().pending.is_empty());
    }
    let targets = queue
        .lock()
        .gate_owners
        .as_ref()
        .unwrap()
        .controls()
        .to_vec();
    {
        let mut state = queue.lock();
        // Simulate the outer worker finishing the dynamic barrier.
        state.dynamic_lanes.refresh(false, false, targets);
        state.dynamic_lanes.topology_pending = false;
        stage.announce(&mut state);
        assert!(
            state
                .notice
                .as_deref()
                .is_none_or(|text| !text.contains("effect applied"))
        );
        state.dynamic_pending = false;
        stage.announce(&mut state);
        if response == Response::BeforeBarrier {
            assert!(state.notice.as_deref().unwrap().contains("next Play"));
        }
    }
    let send = if response == Response::DisableSend {
        before.channels[0].pre[0].id.clone()
    } else {
        source.post[1].id.clone()
    };
    if matches!(
        response,
        Response::Full
            | Response::Mute
            | Response::DisableSend
            | Response::ChangedSendSite
            | Response::LostOwner
    ) {
        assert!(log.lock().unwrap().shown().is_none());
        assert_eq!(
            queue.lock().notice.as_deref(),
            Some(crate::engine::live::mixer::INSERTION_APPLIED)
        );
        confirmed(&queue, &sounding);
    }
    if matches!(
        response,
        Response::Mute | Response::DisableSend | Response::ChangedSendSite
    ) {
        let edit = if response == Response::Mute {
            MixerEdit::SetChannelGates {
                target: source.id,
                muted: Some(true),
                solo: None,
            }
        } else {
            MixerEdit::SetEntryEnabled {
                target: send,
                enabled: false,
            }
        };
        perform(&mut history, edit);
        let kind = history.live_change(false).unwrap();
        live.commit(history.document(), kind);
        let update = queue.lock().pending.pop_front();
        if response == Response::ChangedSendSite {
            assert!(update.is_none());
            assert!(
                queue
                    .take_notice()
                    .unwrap()
                    .contains("confirmed manual Send")
            );
            confirmed(&queue, &sounding);
            return;
        }
        let Some(Pending::Routing(update)) = update else {
            panic!(
                "missing protective graph update for {response:?} {kind:?}: {:?}",
                queue.take_notice()
            )
        };
        assert!(update.dependency.is_none());
        let current = queue.lock().gate_owners.clone().unwrap();
        let mut published = false;
        queue
            .deliver_routing_with(update, &log, |mut candidate, _| {
                published = true;
                assert!(candidate.gates_only());
                assert_eq!(candidate.send_closure(), response == Response::DisableSend);
                let next = candidate.resolve_dynamic(&current, 256, 1024).unwrap();
                assert_eq!(next.cold_placements(), sounding);
                assert_eq!(candidate.graph().sends[0].gate, 0.);
                if response == Response::DisableSend {
                    assert_eq!(candidate.graph().sends[1].gate, 1.);
                }
                gain_receipt(candidate.revision(), 2)
            })
            .unwrap();
        assert!(published);
        assert!(!live.dependencies.requires_handoff());
        assert!(queue.lock().pending.is_empty());
        confirmed(&queue, &sounding);
        return;
    }
    if response == Response::LostOwner {
        // Same revision and owner values; no authority to rebase to a different Arc.
        let mut state = queue.lock();
        let copy = state.gate_owners.as_ref().unwrap().as_ref().clone();
        state.gate_owners = Some(Arc::new(copy));
    }
    if response != Response::Full {
        if !matches!(response, Response::Early | Response::BeforeBarrier) {
            assert!(resolve(&mut history, &mut live));
        }
        assert!(queue.lock().pending.is_empty());
        if matches!(
            response,
            Response::Early | Response::BeforeBarrier | Response::Refuse | Response::Stale
        ) {
            perform(
                &mut history,
                MixerEdit::SetSendAmount {
                    target: send,
                    amount: 0.625,
                },
            );
            live.commit(history.document(), history.live_change(false).unwrap());
            while let Some(pending) = {
                let mut state = queue.lock();
                state.pending.pop_front()
            } {
                let Pending::Routing(update) = pending else {
                    panic!("unexpected control update")
                };
                assert!(update.dependency.is_none());
                queue
                    .deliver_routing_with(update, &log, |_, _| panic!("Send leaked waiting group"))
                    .unwrap();
            }
            assert!(queue.take_notice().is_some());
        }
        return;
    }
    confirmed(&queue, &sounding);
    assert!(!resolve(&mut history, &mut live));
    assert_eq!(
        queue.take_notice().as_deref(),
        Some(crate::engine::live::DEFERRED)
    );
    let group = history.document().mixer_snapshot();
    let post = &group.channels[0].post;
    let mut moved = vec![
        (a.clone(), 1, 0),
        (c.clone(), 1, 0),
        independent.clone(),
        (last.clone(), 5, 0),
    ];
    let mut stages = Vec::new();
    if correction {
        sounding.insert(1, (x.clone(), 1, 0));
        moved.insert(2, (x, 1, 0));
        stages.push((insertion + 1, sounding));
    }
    stages.push((insertion + 2, moved.clone()));
    moved.splice(
        1..1,
        [(post[1].id.clone(), 1, 0), (post[2].id.clone(), 1, 0)],
    );
    stages.push((observed + 1, moved));
    for (revision, expected) in stages {
        let Some(Pending::Routing(update)) = queue.lock().pending.pop_front() else {
            panic!("missing stage {revision}")
        };
        assert_eq!(update.document.revision(), revision);
        queue
            .deliver_routing_with(update, &log, |candidate, _| {
                assert_eq!(candidate.revision(), revision);
                gain_receipt(revision, revision.into())
            })
            .unwrap();
        confirmed(&queue, &expected);
    }
    assert!(queue.lock().pending.is_empty());
    assert_eq!(queue.lock().blocked_cold_inserts, None);
    assert_eq!(live.revision, observed + 1);
    assert_eq!(history.position().cursor, 5);
}
