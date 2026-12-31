//! Score playback with saved inserts and new inserts in one ordered rack.
mod dependent;
mod retirement;
use super::dynamic::edit;
use super::*;
use crate::history::ProjectHistory;

fn saved(source_insert: bool) -> ProjectDocument {
    let xml = include_str!("../../../../../../../rust/fixtures/live-terminal-return.blue").replace(
        "<outChannel>Room</outChannel>",
        "<outChannel>Master</outChannel>",
    );
    let mut doc = ProjectDocument::default();
    assert!(doc.load_xml(&xml, "ordered.blue", "ordered").ok);
    let [source, _, master] = doc.mixer_snapshot().channels.try_into().unwrap();
    let trim = |channel| MixerEdit::AddEffect {
        channel,
        tap: MixerTap::Post,
        edits: vec![EffectEdit::Definition {
            name: "Trim".into(),
            inputs: 2,
            outputs: 2,
            modern: true,
            code: "aout1 = ain1 * 0.5\naout2 = ain2 * 0.25".into(),
            comments: String::new(),
        }],
    };
    edit(&mut doc, trim(master.id));
    if source_insert {
        edit(&mut doc, trim(source.id));
        let target = doc.mixer_snapshot().channels[0].post[1].id.clone();
        edit(
            &mut doc,
            MixerEdit::MoveEntry {
                target,
                tap: MixerTap::Post,
                index: 0,
            },
        );
    }
    let xml = doc.project().unwrap().checked_save_xml().unwrap();
    let mut reopened = ProjectDocument::default();
    assert!(reopened.load_xml(&xml, "ordered.blue", "ordered").ok);
    reopened
}

#[test]
fn unsupported_routing_propagates_to_ordinary_playback_unless_a_fixed_rack_exists() {
    for source_insert in [true, false] {
        let doc = saved(source_insert);
        let plan = doc.to_realtime_engine_plan().unwrap();
        let mut startup = MixerStartup::prepare(&doc, &plan).unwrap();
        let MixerStartup::Routing(layout, fixed, _) = &startup else {
            panic!("expected an ordered routing startup")
        };
        assert!(layout.dynamic_owners().unwrap().supports_cold_placements());
        assert_eq!(fixed.is_none(), source_insert);
        assert_eq!(
            doc.prepare_live_mixer_startup(&plan).is_err(),
            source_insert
        );
        let queue = Queue::default();
        let mut attempts = 0;
        let result = startup.admit(&queue, &Default::default(), |choice| {
            attempts += 1;
            match choice {
                MixerStartup::Routing(..) => Err(EngineError::UnsupportedCapability("routing")),
                MixerStartup::Effects(fixed) => {
                    assert!(fixed.matches_plan(&plan));
                    assert_eq!(fixed.initial().processors.len(), 1);
                    Ok(())
                }
            }
        });
        if source_insert {
            assert!(matches!(
                result,
                Err(EngineError::UnsupportedCapability("routing"))
            ));
            assert_eq!(attempts, 1);
            assert!(matches!(startup, MixerStartup::Routing(_, None, _)));
        } else {
            result.unwrap();
            assert_eq!(attempts, 2);
            assert!(matches!(startup, MixerStartup::Effects(_)));
        }
        assert!(queue.lock().gate_owners.is_none());
    }
}

type Placement = (String, usize, usize);

fn confirmed(queue: &Queue, expected: &[Placement]) {
    let state = queue.lock();
    assert_eq!(
        state.gate_owners.as_ref().unwrap().cold_placements(),
        expected
    );
    assert!(
        state
            .audible_rack
            .as_ref()
            .unwrap()
            .processors
            .iter()
            .map(|effect| &effect.key)
            .eq(expected.iter().map(|(key, ..)| key))
    );
}

fn publish(queue: &Queue, expected: &[Placement]) {
    let Some(Pending::Routing(update)) = queue.lock().pending.pop_front() else {
        panic!("expected an ordered routing proposal")
    };
    queue
        .deliver_routing_with(update, &Log::default(), |candidate, _| {
            assert!(!candidate.retain_effect());
            gain_receipt(candidate.revision(), u64::from(candidate.revision()))
        })
        .unwrap();
    assert_eq!(queue.take_notice(), None);
    confirmed(queue, expected);
}

fn commit(history: &mut ProjectHistory, live: &mut Live, edit: MixerEdit) {
    let op = ProjectOperation::Mixer(history.document().mixer_patch(edit));
    history
        .perform(op, "Mixer edit", &[], None)
        .unwrap()
        .unwrap();
    assert!(!live.commit(history.document(), history.live_change(false).unwrap()));
}

#[test]
fn saved_and_copied_inserts_keep_their_order_across_a_send_an_occupied_tap_and_undo() {
    let doc = saved(true);
    let [source, _, master] = doc.mixer_snapshot().channels.try_into().unwrap();
    assert!(source.post[1].send.is_some());
    let first = (source.post[0].id.clone(), 1, 0);
    let last = (master.post[0].id.clone(), 5, 0);
    let home = [first.clone(), last.clone()];
    let plan = Arc::new(doc.to_realtime_engine_plan().unwrap());
    let startup = MixerStartup::prepare(&doc, &plan).unwrap();
    let MixerStartup::Routing(_, None, state) = &startup else {
        panic!("expected a routed-only startup")
    };
    let mut live = Live::new(plan, state.as_ref().clone());
    let mut history = ProjectHistory::new(doc);
    let queue = live.queue();
    queue.activate_mixer(&startup);
    confirmed(&queue, &home);
    assert_eq!(queue.lock().routed_queued.as_ref().unwrap().cold, home);

    // Same rack and same Send graph. Only the position relative to the Send changes.
    commit(
        &mut history,
        &mut live,
        MixerEdit::MoveEntry {
            target: first.0.clone(),
            tap: MixerTap::Post,
            index: 2,
        },
    );
    confirmed(&queue, &home);
    let after = (first.0.clone(), 1, 1);
    let split = [after.clone(), last.clone()];
    publish(&queue, &split);
    commit(
        &mut history,
        &mut live,
        MixerEdit::DuplicateEffect {
            target: first.0.clone(),
        },
    );
    let copy = history.document().mixer_snapshot().channels[0].post[2]
        .id
        .clone();
    assert_ne!(copy, first.0);
    assert_ne!(copy, last.0);
    let copied = [after.clone(), (copy.clone(), 1, 1), last.clone()];
    publish(&queue, &copied);

    commit(
        &mut history,
        &mut live,
        MixerEdit::MoveEntryTo {
            target: copy.clone(),
            channel: master.id,
            tap: MixerTap::Post,
            index: 0,
        },
    );
    let moved = [after.clone(), (copy.clone(), 5, 0), last.clone()];
    publish(&queue, &moved);
    commit(
        &mut history,
        &mut live,
        MixerEdit::MoveEntry {
            target: copy.clone(),
            tap: MixerTap::Post,
            index: 2,
        },
    );
    publish(&queue, &[after, last, (copy, 5, 0)]);
    for expected in [&moved[..], &copied, &split, &home] {
        history.travel(false).unwrap().unwrap();
        assert!(!live.commit(history.document(), history.live_change(true).unwrap()));
        publish(&queue, expected);
    }
    assert!(!history.dirty());
    assert!(queue.lock().pending.is_empty());
}

// Keep these gate checks on the negotiated profile too. Its proposals are
// resolved against actual owners before the host can acknowledge a no-op.
fn with_sends() -> (Pass, Queue) {
    let mut pass = Pass::new(true);
    let startup = MixerStartup::prepare(&pass.doc, &pass.plan).unwrap();
    let MixerStartup::Routing(layout, _, state) = &startup else {
        panic!("expected live routing with startup effects");
    };
    assert!(layout.dynamic_owners().unwrap().supports_cold_placements());
    let live = Live::new(pass.plan.clone(), state.as_ref().clone());
    let queue = live.queue();
    queue.activate_mixer(&startup);
    pass.player.live = Some(live);
    (pass, queue)
}

fn dispatch(queue: &Queue, unchanged: bool) -> LiveMixerRoutingGraph {
    let Some(Pending::Routing(update)) = queue.lock().pending.pop_front() else {
        panic!("expected an ordered routing proposal");
    };
    let owners = queue.lock().gate_owners.clone().unwrap();
    let before = queue.lock().audible_graph.clone().unwrap();
    queue
        .deliver_routing_with(update, &Log::default(), |mut proposal, _| {
            proposal.resolve_dynamic(&owners, 256, 1024).unwrap();
            if unchanged {
                assert_eq!(*proposal.graph(), before);
                Ok(None)
            } else {
                gain_receipt(proposal.revision(), u64::from(proposal.revision()))
            }
        })
        .unwrap();
    queue.lock().audible_graph.clone().unwrap()
}

#[test]
fn ordered_mute_masked_by_solo_keeps_its_confirmed_owner_after_removal() {
    use blue_data::project::ArrangementEdit;
    let (mut pass, queue) = with_sends();
    let second = pass.channel("2");
    let solo = |value| MixerEdit::SetChannelGates {
        target: second.clone(),
        muted: None,
        solo: Some(value),
    };
    pass.apply(solo(true));
    let heard = dispatch(&queue, false);
    assert_eq!(heard.strips[0].gate, 0.);
    pass.apply(MixerEdit::SetChannelGates {
        target: pass.channel("1"),
        muted: Some(true),
        solo: None,
    });
    assert_eq!(dispatch(&queue, true), heard);
    let target = pass.doc.instrument_targets()[0].id.clone();
    let patch = pass
        .doc
        .arrangement_patch(ArrangementEdit::Remove { target });
    let removed = pass
        .doc
        .submit(ProjectOperation::Arrangement(patch))
        .unwrap()
        .unwrap();
    pass.follow(&removed);
    pass.apply(solo(false));
    let graph = dispatch(&queue, false);
    assert_eq!(graph.strips[0].gate, 0.);
    assert!(graph.sends.iter().all(|s| s.gate == 0.));
    assert_eq!(graph.strips[2].gate, 1.);
}

#[test]
fn refused_definition_does_not_block_a_safety_mute_on_the_sounding_graph() {
    let (mut pass, queue) = with_sends();
    let channel = pass.channel("Master");
    let code = include_str!("../../../../../../../rust/fixtures/live-delay.blue")
        .split_once("<code>")
        .unwrap()
        .1
        .split_once("</code>")
        .unwrap()
        .0;
    let definition = |seconds| EffectEdit::Definition {
        name: "Delay".into(),
        inputs: 2,
        outputs: 2,
        modern: true,
        code: code.replace("0.04", seconds),
        comments: String::new(),
    };
    pass.apply(MixerEdit::AddEffect {
        channel: channel.clone(),
        tap: MixerTap::Post,
        edits: vec![definition("0.04")],
    });
    dispatch(&queue, false);
    let installed = queue.lock().audible_rack.clone().unwrap();
    assert!(installed.processors[1].stateful.is_some());
    pass.apply(MixerEdit::EditEffect {
        target: pass.entry("Master", 1),
        edits: vec![definition("0.08")],
    });
    let Some(Pending::Routing(update)) = queue.lock().pending.pop_front() else {
        panic!("expected a refused definition change");
    };
    let owners = queue.lock().gate_owners.clone().unwrap();
    queue
        .deliver_routing_with(update, &Log::default(), |mut proposal, _| {
            let Err(error) = proposal.resolve_dynamic(&owners, 256, 1024) else {
                panic!("changed definition installed");
            };
            Err(DeliveryError::Rejected(error.to_string()))
        })
        .unwrap();
    assert!(queue.take_notice().is_some());
    let before = queue.lock().audible_graph.clone().unwrap();
    assert!(before.sends[0].enabled);
    pass.apply(MixerEdit::SetEntryEnabled {
        target: pass.entry("1", 0),
        enabled: false,
    });
    let mut closed = before;
    closed.sends[0].enabled = false;
    closed.sends[0].gate = 0.;
    assert_eq!(dispatch(&queue, false), closed);
    assert!(queue.take_notice().is_some());
    assert_eq!(queue.lock().audible_rack.as_ref(), Some(&installed));
    pass.apply(MixerEdit::SetChannelGates {
        target: channel,
        muted: Some(true),
        solo: None,
    });
    assert_eq!(dispatch(&queue, false).strips.last().unwrap().gate, 0.);
    assert_eq!(queue.lock().audible_rack.as_ref(), Some(&installed));
}

#[test]
fn removing_a_soloed_source_releases_only_its_solo_on_the_confirmed_graph() {
    use blue_data::project::ArrangementEdit;
    for muted in [false, true] {
        let (mut pass, queue) = with_sends();
        let first = pass.channel("1");
        pass.apply(MixerEdit::SetChannelGates {
            target: first.clone(),
            muted: Some(muted),
            solo: Some(true),
        });
        let soloed = dispatch(&queue, false);
        assert_eq!(soloed.strips[1].gate, 0.);
        assert_eq!(soloed.strips[2].gate, 0.);
        let original = queue.lock().gate_owners.clone().unwrap();
        let layout = queue.lock().routing.clone().unwrap();
        let target = pass.doc.instrument_targets()[0].id.clone();
        let patch = pass
            .doc
            .arrangement_patch(ArrangementEdit::Remove { target });
        let removed = pass
            .doc
            .submit(ProjectOperation::Arrangement(patch))
            .unwrap()
            .unwrap();
        pass.follow(&removed);
        assert!(pass.notice().unwrap().contains("next Play"));
        assert_eq!(queue.lock().audible_graph.as_ref(), Some(&soloed));

        // A pending processor move still bars opening a path. It cannot
        // use the lost Solo button to authorize a different installation.
        let mut moved = pass.doc.clone();
        edit(
            &mut moved,
            MixerEdit::MoveEntryTo {
                target: pass.entry("Master", 0),
                channel: pass.channel("2"),
                tap: MixerTap::Pre,
                index: 0,
            },
        );
        let mut pending = moved.live_mixer_routing_gates(&layout).unwrap();
        assert!(pending.resolve_dynamic(&original, 256, 1024).is_err());

        let released = dispatch(&queue, false);
        assert_eq!(released.strips[1].gate, 1.);
        assert_eq!(released.strips[2].gate, 1.);
        let gate = if muted { 0. } else { 1. };
        assert_eq!(released.strips[0].gate, gate);
        assert_eq!(released.sends.len(), 2);
        assert!(released.sends.iter().all(|s| s.gate == gate));
        let confirmed = queue.lock().gate_owners.clone().unwrap();
        assert!(!confirmed.same_switches(&original));
        assert_eq!(confirmed.controls(), original.controls());
        assert_eq!(confirmed.cold_placements(), original.cold_placements());

        let restored = pass.doc.replay(&removed.inverse).unwrap();
        pass.follow(&restored);
        assert_eq!(pass.channel("1"), first);
        assert_eq!(dispatch(&queue, false), soloed);
        assert!(
            queue
                .lock()
                .gate_owners
                .as_ref()
                .unwrap()
                .same_switches(&original)
        );
    }
}

#[test]
fn ordered_send_can_close_but_not_reopen_while_an_unsupported_insert_waits() {
    let mut doc = saved(false);
    let [source, _, master] = doc.mixer_snapshot().channels.try_into().unwrap();
    let toggle = |enabled| MixerEdit::SetEntryEnabled {
        target: source.post[0].id.clone(),
        enabled,
    };
    let plan = Arc::new(doc.to_realtime_engine_plan().unwrap());
    let startup = MixerStartup::prepare(&doc, &plan).unwrap();
    let MixerStartup::Routing(layout, _, state) = &startup else {
        panic!("expected ordered routing");
    };
    let mut live = Live::new(plan, state.as_ref().clone());
    let queue = live.queue();
    queue.activate_mixer(&startup);
    let owners = queue.lock().gate_owners.clone().unwrap();
    assert!(owners.supports_cold_placements());
    let original = layout.graph.clone();
    assert!(original.sends[0].enabled);
    assert_eq!(original.sends[0].gate, 1.);

    // An empty definition cannot enter the rack. The original trim stays live.
    let kind = edit(
        &mut doc,
        MixerEdit::AddEffect {
            channel: master.id,
            tap: MixerTap::Post,
            edits: vec![],
        },
    );
    assert!(live.commit(&doc, kind));
    let mut player = crate::engine::Player::default();
    player.publish_delivery(queue.take_delivery().unwrap());
    assert!(!player.new_notice);
    let log = &player.log;
    assert!(log.lock().unwrap().has_mixer_warning());
    assert!(queue.lock().pending.is_empty());
    assert!(doc.live_mixer_routing_update(layout).is_err());
    let rejected = doc.mixer_snapshot().channels[2].post[1].id.clone();

    let kind = edit(&mut doc, toggle(false));
    live.commit(&doc, kind);
    let Some(Pending::Routing(mut update)) = queue.lock().pending.pop_front() else {
        panic!("expected the manual Send closure");
    };
    // A declined control write fences openings, including on gate-only delivery.
    update.block_open = true;
    let mut closed = original.clone();
    closed.sends[0].enabled = false;
    closed.sends[0].gate = 0.;
    queue
        .deliver_routing_with(update, log, |mut candidate, _| {
            assert!(
                candidate.send_closure() && candidate.gates_only() && candidate.retain_effect()
            );
            let confirmed = candidate.resolve_dynamic(&owners, 256, 1024).unwrap();
            assert_eq!(confirmed.cold_placements(), owners.cold_placements());
            assert_eq!(candidate.graph(), &closed);
            gain_receipt(candidate.revision(), u64::from(candidate.revision()))
        })
        .unwrap();
    // A gate-only receipt leaves the uninstalled Master insert pending.
    assert!(log.lock().unwrap().has_mixer_warning());
    assert_eq!(queue.lock().audible_graph.as_ref(), Some(&closed));
    assert_eq!(queue.lock().audible_rack.as_ref(), Some(layout.initial()));
    confirmed(&queue, owners.cold_placements());

    let kind = edit(&mut doc, toggle(true));
    assert!(live.commit(&doc, kind));
    assert!(queue.take_notice().is_some());
    assert!(queue.lock().pending.is_empty());
    assert_eq!(queue.lock().audible_graph.as_ref(), Some(&closed));

    // Only the complete, corrected graph may restore the enabled Send.
    let kind = edit(&mut doc, MixerEdit::RemoveEntry { target: rejected });
    live.commit(&doc, kind);
    assert_eq!(dispatch(&queue, false), original);
    assert_eq!(queue.lock().audible_rack.as_ref(), Some(layout.initial()));
    confirmed(&queue, owners.cold_placements());
}

#[test]
fn undo_restores_solo_on_the_confirmed_graph_while_another_source_is_missing() {
    use blue_data::project::ArrangementEdit;
    let (mut pass, queue) = with_sends();
    let first = pass.channel("1");
    pass.apply(MixerEdit::SetChannelGates {
        target: first.clone(),
        muted: None,
        solo: Some(true),
    });
    let soloed = dispatch(&queue, false);
    assert_eq!(soloed.strips[1].gate, 0.);
    let original = queue.lock().gate_owners.clone().unwrap();
    let layout = queue.lock().routing.clone().unwrap();
    let remove = |pass: &mut Pass, index: usize| {
        let target = pass.doc.instrument_targets()[index].id.clone();
        let patch = pass
            .doc
            .arrangement_patch(ArrangementEdit::Remove { target });
        let change = pass
            .doc
            .submit(ProjectOperation::Arrangement(patch))
            .unwrap()
            .unwrap();
        pass.follow(&change);
        change
    };
    remove(&mut pass, 2);
    assert!(queue.lock().pending.is_empty());
    let removed = remove(&mut pass, 0);
    let released = dispatch(&queue, false);
    assert_eq!(released.strips[1].gate, 1.);

    // Only source 1 returns. Source 3 still prevents a full route update.
    let restored = pass.doc.replay(&removed.inverse).unwrap();
    pass.follow(&restored);
    assert_eq!(pass.channel("1"), first);
    assert_eq!(pass.doc.instrument_targets().len(), 2);
    assert!(pass.doc.live_mixer_routing_update(&layout).is_err());
    assert_eq!(queue.lock().audible_graph.as_ref(), Some(&released));
    assert_eq!(dispatch(&queue, false), soloed);
    assert!(
        queue
            .lock()
            .gate_owners
            .as_ref()
            .unwrap()
            .same_switches(&original)
    );
}

fn saved_subchannels(outgoing: bool) -> ProjectDocument {
    let xml = include_str!("../../../../../../../rust/fixtures/live-terminal-return.blue");
    let mut doc = ProjectDocument::default();
    assert!(doc.load_xml(xml, "room.blue", "room").ok);
    edit(&mut doc, MixerEdit::AddSubchannel {});
    let [_, room, hall, _] = doc.mixer_snapshot().channels.try_into().unwrap();
    if outgoing {
        for tap in [MixerTap::Pre, MixerTap::Post] {
            edit(
                &mut doc,
                MixerEdit::AddSend {
                    channel: room.id.clone(),
                    tap,
                    destination: hall.id.clone(),
                },
            );
        }
    }
    let xml = doc.project().unwrap().checked_save_xml().unwrap();
    let mut saved = ProjectDocument::default();
    assert!(saved.load_xml(&xml, "saved.blue", "saved").ok);
    saved
}

#[test]
fn saved_subchannel_removal_reaches_the_ordered_queue_and_undo_restores_its_edges() {
    for outgoing in [false, true] {
        let saved = saved_subchannels(outgoing);
        let target = saved.mixer_snapshot().channels[1].id.clone();
        let plan = Arc::new(saved.to_realtime_engine_plan().unwrap());
        let startup = MixerStartup::prepare(&saved, &plan).unwrap();
        let MixerStartup::Routing(route, _, state) = &startup else {
            panic!("expected an ordered Score")
        };
        assert!(route.dynamic_owners().unwrap().supports_cold_placements());
        let mut live = Live::new(plan, state.as_ref().clone());
        let mut history = ProjectHistory::new(saved);
        let queue = live.queue();
        queue.activate_mixer(&startup);
        commit(
            &mut history,
            &mut live,
            MixerEdit::RemoveSubchannel { target },
        );
        assert!(history.dirty());
        let reduced = dispatch(&queue, false);
        assert_eq!(reduced.strips.len(), 3);
        let master = route.graph.strips.last().unwrap();
        assert_eq!(reduced.strips.last(), Some(master));
        assert_eq!(reduced.strips[0].output, master.slot);
        assert_eq!(reduced.sends.len(), 1);
        assert_eq!(reduced.sends[0].destination, master.slot);
        history.travel(false).unwrap().unwrap();
        assert!(!live.commit(history.document(), history.live_change(true).unwrap()));
        let restored = dispatch(&queue, false);
        assert_eq!(restored.strips.len(), 4);
        assert_eq!(restored.strips.last(), Some(master));
        assert_eq!(restored.sends.len(), if outgoing { 3 } else { 1 });
        assert_eq!(restored.strips[0].output, restored.strips[1].slot);
        assert_eq!(restored.sends[0].destination, restored.strips[1].slot);
        assert!(!history.dirty());
        assert_eq!(queue.take_notice(), None);
    }
}

#[test]
fn saved_outgoing_subchannel_send_negotiates_ordered_score_or_keeps_stock() {
    let mut saved = saved_subchannels(true);
    let plan = saved.to_realtime_engine_plan().unwrap();
    let mut startup = MixerStartup::prepare(&saved, &plan).unwrap();
    let MixerStartup::Routing(route, None, _) = &startup else {
        panic!("expected ordered routing only")
    };
    assert!(route.dynamic_owners().unwrap().supports_cold_placements());
    assert_eq!(route.graph.sends.len(), 3);
    let queue = Queue::default();
    let result = startup.admit::<()>(&queue, &Default::default(), |_| {
        Err(EngineError::UnsupportedCapability("ordered"))
    });
    assert!(matches!(result, Err(EngineError::UnsupportedCapability(_))));
    assert!(queue.lock().gate_owners.is_none());
    let [_, room, hall, _] = saved.mixer_snapshot().channels.try_into().unwrap();
    edit(
        &mut saved,
        MixerEdit::AddSend {
            channel: room.id,
            tap: MixerTap::Pre,
            destination: hall.id,
        },
    );
    let stock = saved.to_realtime_engine_plan().unwrap();
    assert!(MixerStartup::prepare(&saved, &stock).is_none());
}

mod rejection;

#[test]
fn an_initial_bypass_is_uninstalled_but_still_part_of_the_authored_origin() {
    let mut doc = saved(true);
    let target = doc.mixer_snapshot().channels[0].post[0].id.clone();
    edit(
        &mut doc,
        MixerEdit::SetEntryEnabled {
            target: target.clone(),
            enabled: false,
        },
    );
    let plan = Arc::new(doc.to_realtime_engine_plan().unwrap());
    let startup = MixerStartup::prepare(&doc, &plan).unwrap();
    let MixerStartup::Routing(layout, _, _) = &startup else {
        panic!("expected ordered Score admission")
    };
    let queue = Queue::default();
    queue.activate_mixer(&startup);
    let origin = ParallelOrigin::capture(&queue.lock(), None).unwrap();
    assert!(origin.owners.supports_cold_placements());
    assert_eq!(origin.owners.cold_placements().len(), 2);
    assert_eq!(origin.rack.as_ref().unwrap().processors.len(), 1);
    let matches = |doc: &ProjectDocument| {
        let mut proposal = doc.live_mixer_routing_update(layout).unwrap();
        let resolved = proposal.resolve_dynamic(&origin.owners, 256, 1024).unwrap();
        origin.matches(&proposal, &resolved)
    };
    assert!(matches(&doc));
    edit(
        &mut doc,
        MixerEdit::MoveEntry {
            target,
            tap: MixerTap::Post,
            index: 2,
        },
    );
    assert!(doc.mixer_snapshot().channels[0].post[0].send.is_some());
    assert!(!matches(&doc));
}

impl crate::engine::Player {
    // Equal definitions can sound identical even if the wrong copy owns
    // the slot. Read the confirmed rack, independent of the editor snapshot.
    pub(crate) fn installed_mixer_processors(&self) -> Vec<(String, bool)> {
        let queue = self.live.as_ref().unwrap().queue();
        let state = queue.lock();
        state
            .audible_rack
            .as_ref()
            .unwrap()
            .processors
            .iter()
            .map(|processor| (processor.key.clone(), processor.enabled))
            .collect()
    }
}
