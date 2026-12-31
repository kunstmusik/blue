//! Exercise the desktop queue separately from the native sound proof.
use super::dynamic::{edit, start};
use super::*;

fn insert(channel: &str) -> MixerEdit {
    MixerEdit::AddEffect {
        channel: channel.to_owned(),
        tap: MixerTap::Pre,
        edits: vec![EffectEdit::Definition {
            name: "Gain".into(),
            inputs: 2,
            outputs: 2,
            modern: true,
            code: "aout1 = ain1 * 0.25\naout2 = ain2 * 0.5".into(),
            comments: String::new(),
        }],
    }
}

fn pop(queue: &Queue) -> RoutingUpdate {
    let Some(Pending::Routing(update)) = queue.lock().pending.pop_front() else {
        panic!("expected an ordered route proposal")
    };
    update
}

fn installed(queue: &Queue, expected: &[(String, usize, usize)]) {
    queue
        .deliver_routing_with(pop(queue), &Log::default(), |candidate, _| {
            assert!(!candidate.retain_effect());
            gain_receipt(candidate.revision(), u64::from(candidate.revision()))
        })
        .unwrap();
    assert_eq!(queue.take_notice(), None);
    let state = queue.lock();
    let owners = state.gate_owners.as_ref().unwrap();
    assert!(owners.supports_cold_placements());
    assert_eq!(owners.cold_placements(), expected);
    assert_eq!(
        state.audible_rack.as_ref().unwrap().processors.len(),
        expected.len()
    );
}

#[test]
fn copied_insert_moves_across_a_send_with_independent_bypass_retirement_and_history() {
    let (mut doc, mut live, startup) = start();
    let queue = live.queue();
    queue.activate_mixer(&startup);
    let source = doc.mixer_snapshot().channels[0].id.clone();
    let kind = edit(&mut doc, insert(&source));
    assert_eq!(kind, LiveEdit::MixerStructure);
    assert!(!live.commit(&doc, kind));
    let first = doc.mixer_snapshot().channels[0].pre[0].id.clone();
    let one = (first.clone(), 0, 0);
    installed(&queue, std::slice::from_ref(&one));
    for operation in [
        MixerEdit::DuplicateEffect {
            target: first.clone(),
        },
        MixerEdit::AddSubchannel {},
    ] {
        let kind = edit(&mut doc, operation);
        assert!(!live.commit(&doc, kind));
    }
    let copy = doc.mixer_snapshot().channels[0].pre[1].id.clone();
    let pair = [one.clone(), (copy.clone(), 0, 0)];
    installed(&queue, &pair);
    installed(&queue, &pair);
    let room = doc.mixer_snapshot().channels[1].id.clone();
    let kind = edit(
        &mut doc,
        MixerEdit::AddSend {
            channel: source.clone(),
            tap: MixerTap::Pre,
            destination: room.clone(),
        },
    );
    assert!(!live.commit(&doc, kind));
    installed(&queue, &pair);
    let op = MixerEdit::MoveEntry {
        target: copy.clone(),
        tap: MixerTap::Pre,
        index: 3,
    };
    let change = doc
        .submit(ProjectOperation::Mixer(doc.mixer_patch(op)))
        .unwrap()
        .unwrap();
    let MixerStartup::Routing(layout, ..) = &startup else {
        unreachable!()
    };
    let after = routes(&queue, layout, &doc).unwrap();
    {
        let state = queue.lock();
        let before = state.routed_queued.as_ref().unwrap();
        assert_eq!(before.rack, after.rack);
        assert_eq!(before.graph, after.graph);
        assert!(!same_routes(before, &after));
    }
    let split = [one.clone(), (copy.clone(), 0, 1)];
    assert!(!live.commit(&doc, change.inverse.live_edit().unwrap()));
    installed(&queue, &split);
    let undo = doc.replay(&change.inverse).unwrap();
    assert!(!live.commit(&doc, undo.inverse.live_edit().unwrap()));
    installed(&queue, &pair);
    let redo = doc.replay(&undo.inverse).unwrap();
    assert!(!live.commit(&doc, redo.inverse.live_edit().unwrap()));
    installed(&queue, &split);
    let kind = edit(
        &mut doc,
        MixerEdit::MoveEntryTo {
            target: copy.clone(),
            channel: room,
            tap: MixerTap::Post,
            index: 0,
        },
    );
    assert!(!live.commit(&doc, kind));
    let moved = [one.clone(), (copy.clone(), 5, 0)];
    installed(&queue, &moved);
    let kind = edit(
        &mut doc,
        MixerEdit::SetEntryEnabled {
            target: copy.clone(),
            enabled: false,
        },
    );
    assert!(!live.commit(&doc, kind));
    installed(&queue, &moved);
    assert!(!queue.lock().audible_rack.as_ref().unwrap().processors[1].enabled);
    let kind = edit(&mut doc, MixerEdit::RemoveEntry { target: copy });
    assert!(!live.commit(&doc, kind));
    installed(&queue, &[one]);
}

#[test]
fn locally_or_remotely_declined_move_cannot_ride_an_independent_edit() {
    for blocked in [true, false] {
        let (mut doc, mut live, startup) = start();
        let queue = live.queue();
        queue.activate_mixer(&startup);
        let source = doc.mixer_snapshot().channels[0].id.clone();
        let kind = edit(&mut doc, insert(&source));
        assert!(!live.commit(&doc, kind));
        let key = doc.mixer_snapshot().channels[0].pre[0].id.clone();
        let original = [(key.clone(), 0, 0)];
        installed(&queue, &original);
        let move_to = |tap| MixerEdit::MoveEntry {
            target: key.clone(),
            tap,
            index: 0,
        };
        let kind = edit(&mut doc, move_to(MixerTap::Post));
        assert!(!live.commit(&doc, kind));
        let mut update = pop(&queue);
        update.block_open = blocked;
        queue
            .deliver_routing_with(update, &Log::default(), |_, _| {
                assert!(!blocked);
                Err(DeliveryError::Rejected("declined".into()))
            })
            .unwrap();
        assert!(queue.take_notice().unwrap().contains("not applied"));
        let extra = doc
            .submit(ProjectOperation::Mixer(
                doc.mixer_patch(MixerEdit::AddSubchannel {}),
            ))
            .unwrap()
            .unwrap();
        assert!(!live.commit(&doc, extra.inverse.live_edit().unwrap()));
        queue
            .deliver_routing_with(pop(&queue), &Log::default(), |_, _| {
                panic!("retried a declined move")
            })
            .unwrap();
        assert!(queue.take_notice().unwrap().contains("Restore"));
        assert_eq!(
            queue.lock().gate_owners.as_ref().unwrap().cold_placements(),
            original
        );
        let undo = doc.replay(&extra.inverse).unwrap();
        assert!(!live.commit(&doc, undo.inverse.live_edit().unwrap()));
        queue
            .deliver_routing_with(pop(&queue), &Log::default(), |_, _| {
                panic!("retry on unrelated Undo")
            })
            .unwrap();
        assert!(queue.take_notice().unwrap().contains("Restore"));
        let kind = edit(&mut doc, move_to(MixerTap::Pre));
        assert!(!live.commit(&doc, kind));
        installed(&queue, &original);
        let kind = edit(&mut doc, move_to(MixerTap::Post));
        assert!(!live.commit(&doc, kind));
        installed(&queue, &[(key, 1, 0)]);
    }
}

#[test]
fn unsupported_or_superseded_insert_keeps_the_installed_image() {
    let (mut doc, mut live, startup) = start();
    let queue = live.queue();
    queue.activate_mixer(&startup);
    let source = doc.mixer_snapshot().channels[0].id.clone();
    let kind = edit(&mut doc, insert(&source));
    assert!(!live.commit(&doc, kind));
    let stale = pop(&queue);
    stale.desired.store(doc.revision() + 1, Ordering::Release);
    queue
        .deliver_routing_with(stale, &Log::default(), |_, _| panic!("sent stale request"))
        .unwrap();
    assert!(
        queue
            .lock()
            .gate_owners
            .as_ref()
            .unwrap()
            .cold_placements()
            .is_empty()
    );
    let kind = edit(
        &mut doc,
        MixerEdit::AddEffect {
            channel: source,
            tap: MixerTap::Pre,
            edits: vec![],
        },
    );
    assert!(live.commit(&doc, kind));
    assert!(queue.take_notice().unwrap().contains("next Play"));
    assert!(queue.lock().pending.is_empty());
    assert!(
        queue
            .lock()
            .audible_rack
            .as_ref()
            .unwrap()
            .processors
            .is_empty()
    );
}

#[test]
fn adding_a_master_insert_does_not_defer_an_installed_source_insert() {
    let (mut doc, mut live, startup) = start();
    let queue = live.queue();
    queue.activate_mixer(&startup);
    let [source, master] = doc.mixer_snapshot().channels.try_into().unwrap();
    let kind = edit(&mut doc, insert(&source.id));
    assert!(!live.commit(&doc, kind));
    let first = (doc.mixer_snapshot().channels[0].pre[0].id.clone(), 0, 0);
    installed(&queue, std::slice::from_ref(&first));
    let mut operation = insert(&master.id);
    let MixerEdit::AddEffect { tap, .. } = &mut operation else {
        unreachable!()
    };
    *tap = MixerTap::Post;
    let kind = edit(&mut doc, operation);
    assert_eq!(kind, LiveEdit::MixerEffects);
    assert!(!live.commit(&doc, kind));
    let second = (doc.mixer_snapshot().channels[1].post[0].id.clone(), 3, 0);
    installed(&queue, &[first, second]);
}

#[test]
fn removing_an_invalid_sibling_cannot_install_a_previously_declined_move_or_copy() {
    for copy in [false, true] {
        let (mut doc, mut live, startup) = start();
        let queue = live.queue();
        queue.activate_mixer(&startup);
        let [source, master] = doc.mixer_snapshot().channels.try_into().unwrap();
        let kind = edit(&mut doc, insert(&source.id));
        assert!(!live.commit(&doc, kind));
        let key = doc.mixer_snapshot().channels[0].pre[0].id.clone();
        let original = [(key.clone(), 0, 0)];
        installed(&queue, &original);
        let kind = edit(
            &mut doc,
            MixerEdit::AddEffect {
                channel: master.id.clone(),
                tap: MixerTap::Post,
                edits: vec![],
            },
        );
        assert!(live.commit(&doc, kind));
        assert!(queue.take_notice().is_some());
        let sibling = doc.mixer_snapshot().channels[1].post[0].id.clone();
        let operation = if copy {
            MixerEdit::DuplicateEffect {
                target: key.clone(),
            }
        } else {
            MixerEdit::MoveEntry {
                target: key.clone(),
                tap: MixerTap::Post,
                index: 0,
            }
        };
        let kind = edit(&mut doc, operation);
        assert!(live.commit(&doc, kind));
        assert!(queue.take_notice().is_some());
        assert!(queue.lock().pending.is_empty());
        let kind = edit(&mut doc, MixerEdit::RemoveEntry { target: sibling });
        assert!(!live.commit(&doc, kind));
        queue
            .deliver_routing_with(pop(&queue), &Log::default(), |_, _| {
                panic!("refused insert escaped")
            })
            .unwrap();
        assert!(queue.take_notice().unwrap().contains("Restore"));
        assert_eq!(
            queue.lock().gate_owners.as_ref().unwrap().cold_placements(),
            original
        );
        let restore = if copy {
            MixerEdit::RemoveEntry {
                target: doc.mixer_snapshot().channels[0].pre[1].id.clone(),
            }
        } else {
            MixerEdit::MoveEntry {
                target: key.clone(),
                tap: MixerTap::Pre,
                index: 0,
            }
        };
        let kind = edit(&mut doc, restore);
        assert!(!live.commit(&doc, kind));
        installed(&queue, &original);
        assert!(queue.lock().blocked_cold_inserts.is_none());
    }
}

fn await_routing(live: &mut Live, startup: &MixerStartup) {
    let MixerStartup::Routing(layout, _, state) = startup else {
        unreachable!()
    };
    live.routed = Some((layout.clone(), state.clone()));
    live.queue().await_mixer();
}

fn invalid_master(channel: &str) -> MixerEdit {
    MixerEdit::AddEffect {
        channel: channel.into(),
        tap: MixerTap::Post,
        edits: vec![],
    }
}

#[test]
fn qualified_master_insert_awaits_admission_before_reporting_playback_status() {
    for accepted in [true, false] {
        let (mut doc, mut live, startup) = start();
        await_routing(&mut live, &startup);
        let queue = live.queue();
        let master = doc.mixer_snapshot().channels[1].id.clone();
        let mut operation = insert(&master);
        let MixerEdit::AddEffect { tap, .. } = &mut operation else {
            unreachable!()
        };
        *tap = MixerTap::Post;
        let kind = edit(&mut doc, operation);
        assert_eq!(kind, LiveEdit::MixerEffects);
        assert!(!live.commit(&doc, kind));
        assert!(queue.take_notice().is_none());
        if accepted {
            queue.activate_mixer(&startup);
            let key = doc.mixer_snapshot().channels[1].post[0].id.clone();
            installed(&queue, &[(key, 3, 0)]);
        } else {
            queue.abandon_mixer();
            assert!(matches!(
                queue.take_delivery(),
                Some(crate::engine::live::DeliveryNotice::MixerWaiting(text))
                    if text.contains("next Play")
            ));
        }
    }
}

#[test]
fn invalid_master_sibling_does_not_claim_the_source_insert_was_moved() {
    let (mut doc, mut live, startup) = start();
    let queue = live.queue();
    queue.activate_mixer(&startup);
    let [source, master] = doc.mixer_snapshot().channels.try_into().unwrap();
    let kind = edit(&mut doc, insert(&source.id));
    assert!(!live.commit(&doc, kind));
    let key = doc.mixer_snapshot().channels[0].pre[0].id.clone();
    installed(&queue, &[(key, 0, 0)]);
    let kind = edit(&mut doc, invalid_master(&master.id));
    assert!(live.commit(&doc, kind));
    let message = queue.take_notice().unwrap();
    assert!(message.contains("different Mixer compilation"), "{message}");
    assert!(!message.contains("moved effect"));
}

#[test]
fn incomplete_startup_and_folded_graphs_keep_unaccepted_inserts_out_of_later_edits() {
    for waiting in [true, false] {
        let (mut doc, mut live, startup) = start();
        let queue = live.queue();
        if waiting {
            await_routing(&mut live, &startup);
        } else {
            queue.activate_mixer(&startup);
        }
        let [source, master] = doc.mixer_snapshot().channels.try_into().unwrap();
        let kind = edit(&mut doc, invalid_master(&master.id));
        if waiting {
            assert!(live.commit(&doc, kind));
        }
        let kind = edit(&mut doc, insert(&source.id));
        live.commit(&doc, if waiting { kind } else { LiveEdit::Compiled });
        if waiting {
            queue.activate_mixer(&startup);
            let original = queue.lock().gate_owners.clone().unwrap();
            queue
                .deliver_routing_with(pop(&queue), &Log::default(), |mut candidate, _| {
                    assert!(candidate.gates_only());
                    // The real host resolves even a switch-only request. With
                    // a pending insertion and no safety mute this must fail.
                    let error = candidate
                        .resolve_dynamic(&original, 256, 1024)
                        .expect_err("blocked insert");
                    Err(DeliveryError::InvalidInput(error.to_string()))
                })
                .unwrap();
            assert!(Arc::ptr_eq(
                queue.lock().gate_owners.as_ref().unwrap(),
                &original
            ));
        }
        if waiting {
            assert!(queue.take_notice().unwrap().contains("not applied"));
        }
        assert!(queue.take_notice().is_some());
        assert!(queue.lock().blocked_cold_inserts.is_some());
        let sibling = doc.mixer_snapshot().channels[1].post[0].id.clone();
        let kind = edit(&mut doc, MixerEdit::RemoveEntry { target: sibling });
        live.commit(&doc, kind);
        queue
            .deliver_routing_with(pop(&queue), &Log::default(), |_, _| {
                panic!("unaccepted trim reached host")
            })
            .unwrap();
        assert!(queue.take_notice().unwrap().contains("Restore"));
        let owner = doc.mixer_snapshot().channels[0].pre[0].id.clone();
        let kind = edit(&mut doc, MixerEdit::RemoveEntry { target: owner });
        live.commit(&doc, kind);
        installed(&queue, &[]);
        assert!(queue.lock().blocked_cold_inserts.is_none());
    }
}

#[test]
fn folded_insertion_declined_by_full_queue_requires_confirmed_restoration() {
    let (mut doc, mut live, startup) = start();
    let queue = live.queue();
    queue.activate_mixer(&startup);
    let source = doc.mixer_snapshot().channels[0].id.clone();
    for _ in 0..128 {
        queue
            .lock()
            .pending
            .push_back(Pending::Controls(blue_data::project::EngineLiveUpdate {
                values: vec![],
                gates: None,
                deferred: None,
                curved: vec![],
            }));
    }
    edit(&mut doc, insert(&source));
    assert!(live.commit(&doc, LiveEdit::Compiled));
    assert!(queue.take_notice().unwrap().contains("Too many"));
    assert!(queue.lock().blocked_cold_inserts.is_some());
    queue.lock().pending.clear();
    let kind = edit(&mut doc, MixerEdit::AddSubchannel {});
    live.commit(&doc, kind);
    queue
        .deliver_routing_with(pop(&queue), &Log::default(), |_, _| {
            panic!("unaccepted trim reached host")
        })
        .unwrap();
    assert!(queue.take_notice().unwrap().contains("Restore"));
}

#[test]
fn a_later_refusal_cannot_block_a_move_queued_after_an_earlier_restoration() {
    let (mut doc, mut live, startup) = start();
    let queue = live.queue();
    queue.activate_mixer(&startup);
    let [source, master] = doc.mixer_snapshot().channels.try_into().unwrap();
    let kind = edit(&mut doc, insert(&source.id));
    assert!(!live.commit(&doc, kind));
    let key = doc.mixer_snapshot().channels[0].pre[0].id.clone();
    let original = [(key.clone(), 0, 0)];
    installed(&queue, &original);
    let kind = edit(&mut doc, invalid_master(&master.id));
    assert!(live.commit(&doc, kind));
    assert!(queue.take_notice().is_some());
    let sibling = doc.mixer_snapshot().channels[1].post[0].id.clone();
    let kind = edit(&mut doc, MixerEdit::RemoveEntry { target: sibling });
    assert!(!live.commit(&doc, kind));
    let kind = edit(
        &mut doc,
        MixerEdit::MoveEntry {
            target: key.clone(),
            tap: MixerTap::Post,
            index: 0,
        },
    );
    assert!(!live.commit(&doc, kind));
    let kind = edit(&mut doc, invalid_master(&master.id));
    assert!(live.commit(&doc, kind));
    assert!(queue.take_notice().is_some());
    installed(&queue, &original);
    installed(&queue, &[(key, 1, 0)]);
    assert_eq!(queue.lock().blocked_cold_inserts, Some(doc.revision()));
}

#[test]
fn a_full_queue_cannot_let_an_unrelated_subchannel_retry_an_undo_after_a_pending_move() {
    let (mut doc, mut live, startup) = start();
    let queue = live.queue();
    queue.activate_mixer(&startup);
    let source = doc.mixer_snapshot().channels[0].id.clone();
    let kind = edit(&mut doc, insert(&source));
    assert!(!live.commit(&doc, kind));
    let key = doc.mixer_snapshot().channels[0].pre[0].id.clone();
    installed(&queue, &[(key.clone(), 0, 0)]);
    let patch = doc.mixer_patch(MixerEdit::MoveEntry {
        target: key.clone(),
        tap: MixerTap::Post,
        index: 0,
    });
    let moved = doc.submit(ProjectOperation::Mixer(patch)).unwrap().unwrap();
    assert!(!live.commit(&doc, moved.inverse.live_edit().unwrap()));
    for _ in 0..127 {
        queue
            .lock()
            .pending
            .push_back(Pending::Controls(blue_data::project::EngineLiveUpdate {
                values: vec![],
                gates: None,
                deferred: None,
                curved: vec![],
            }));
    }
    let undo = doc.replay(&moved.inverse).unwrap();
    assert!(live.commit(&doc, undo.inverse.live_edit().unwrap()));
    assert!(queue.take_notice().unwrap().contains("Too many"));
    installed(&queue, &[(key.clone(), 1, 0)]);
    queue.lock().pending.clear();
    let kind = edit(&mut doc, MixerEdit::AddSubchannel {});
    assert!(!live.commit(&doc, kind));
    queue
        .deliver_routing_with(pop(&queue), &Log::default(), |_, _| panic!("retried Undo"))
        .unwrap();
    assert!(queue.take_notice().unwrap().contains("Restore"));
    assert_eq!(
        queue.lock().gate_owners.as_ref().unwrap().cold_placements(),
        [(key, 1, 0)]
    );
}

#[test]
fn undo_to_startup_before_admission_does_not_leave_a_fallback_notice() {
    let (mut doc, mut live, startup) = start();
    await_routing(&mut live, &startup);
    let queue = live.queue();
    let master = doc.mixer_snapshot().channels[1].id.clone();
    let mut operation = insert(&master);
    let MixerEdit::AddEffect { tap, .. } = &mut operation else {
        unreachable!()
    };
    *tap = MixerTap::Post;
    let change = doc
        .submit(ProjectOperation::Mixer(doc.mixer_patch(operation)))
        .unwrap()
        .unwrap();
    assert!(!live.commit(&doc, change.inverse.live_edit().unwrap()));
    assert!(queue.lock().awaiting_transfer);
    let undo = doc.replay(&change.inverse).unwrap();
    assert!(!live.commit(&doc, undo.inverse.live_edit().unwrap()));
    queue.abandon_mixer();
    assert!(queue.take_notice().is_none());
}

#[test]
fn full_gate_queue_and_rejected_fader_do_not_block_the_first_insert() {
    let (mut doc, mut live, startup) = start();
    let queue = live.queue();
    queue.activate_mixer(&startup);
    let source = doc.mixer_snapshot().channels[0].id.clone();
    for i in 0..128 {
        let kind = edit(
            &mut doc,
            MixerEdit::SetChannelGates {
                target: source.clone(),
                muted: Some(i % 2 == 0),
                solo: None,
            },
        );
        assert!(!live.commit(&doc, kind));
    }
    let kind = edit(
        &mut doc,
        MixerEdit::SetChannelLevel {
            target: source.clone(),
            level: -6.,
        },
    );
    assert!(live.commit(&doc, kind));
    assert!(queue.take_notice().unwrap().contains("Too many"));
    for _ in 0..128 {
        queue
            .deliver_routing_with(pop(&queue), &Log::default(), |candidate, _| {
                assert!(candidate.gates_only());
                gain_receipt(candidate.revision(), u64::from(candidate.revision()))
            })
            .unwrap();
    }
    let kind = edit(&mut doc, insert(&source));
    assert!(!live.commit(&doc, kind));
    let key = doc.mixer_snapshot().channels[0].pre[0].id.clone();
    installed(&queue, &[(key, 0, 0)]);
}

#[test]
fn restoring_panning_cannot_enable_a_copy_declined_before_its_first_token() {
    let (mut doc, mut live, startup) = start();
    let queue = live.queue();
    queue.activate_mixer(&startup);
    let source = doc.mixer_snapshot().channels[0].id.clone();
    let kind = edit(&mut doc, insert(&source));
    assert!(!live.commit(&doc, kind));
    let first = doc.mixer_snapshot().channels[0].pre[0].id.clone();
    let original = [(first.clone(), 0, 0)];
    installed(&queue, &original);
    let kind = edit(
        &mut doc,
        MixerEdit::SetEntryEnabled {
            target: first.clone(),
            enabled: false,
        },
    );
    assert!(!live.commit(&doc, kind));
    installed(&queue, &original);
    let kind = edit(
        &mut doc,
        MixerEdit::DuplicateEffect {
            target: first.clone(),
        },
    );
    assert!(!live.commit(&doc, kind));
    let copy = doc.mixer_snapshot().channels[0].pre[1].id.clone();
    let pair = [(first.clone(), 0, 0), (copy.clone(), 0, 0)];
    queue
        .deliver_routing_with(pop(&queue), &Log::default(), |_, _| Ok(None))
        .unwrap();
    assert!(queue.take_notice().is_none());
    {
        let state = queue.lock();
        assert_eq!(state.gate_owners.as_ref().unwrap().cold_placements(), pair);
        let rack = &state.audible_rack.as_ref().unwrap().processors;
        assert_eq!(rack.len(), 1);
        assert_eq!(rack[0].key, first);
        assert!(!rack[0].enabled);
    }
    let switch = |enabled| MixerEdit::SetEntryEnabled {
        target: copy.clone(),
        enabled,
    };
    let kind = edit(&mut doc, MixerEdit::SetPanningEnabled { enabled: true });
    assert!(live.commit(&doc, kind));
    assert!(queue.take_notice().is_some());
    assert!(queue.lock().blocked_cold_inserts.is_none());
    let kind = edit(&mut doc, switch(true));
    assert_eq!(kind, LiveEdit::Bypass);
    assert!(live.commit(&doc, kind));
    assert!(queue.take_notice().is_some());
    assert!(queue.lock().pending.is_empty());
    assert_eq!(queue.lock().blocked_cold_inserts, Some(doc.revision()));
    let kind = edit(&mut doc, MixerEdit::SetPanningEnabled { enabled: false });
    assert_eq!(kind, LiveEdit::Compiled);
    assert!(live.commit(&doc, kind));
    assert!(queue.take_notice().unwrap().contains("next Play"));
    assert_eq!(queue.lock().pending.len(), 1);
    queue
        .deliver_routing_with(pop(&queue), &Log::default(), |_, _| {
            panic!("retried declined enable")
        })
        .unwrap();
    assert!(
        queue
            .take_notice()
            .unwrap()
            .contains("Restore the confirmed Mixer inserts")
    );

    // Restoring the confirmed disabled copy needs no native change. A
    // subsequent explicit enable can now acquire its first processor.
    let kind = edit(&mut doc, switch(false));
    assert!(!live.commit(&doc, kind));
    queue
        .deliver_routing_with(pop(&queue), &Log::default(), |_, _| Ok(None))
        .unwrap();
    assert!(queue.take_notice().is_none());
    assert!(queue.lock().blocked_cold_inserts.is_none());
    let kind = edit(&mut doc, switch(true));
    assert!(!live.commit(&doc, kind));
    installed(&queue, &pair);
    assert!(queue.lock().audible_rack.as_ref().unwrap().processors[1].enabled);
}

fn constant(master: &str, literal: &str) -> MixerEdit {
    MixerEdit::AddEffect {
        channel: master.to_owned(),
        tap: MixerTap::Pre,
        edits: vec![EffectEdit::Definition {
            name: "Stock Constant Gain".into(),
            inputs: 2,
            outputs: 2,
            modern: true,
            code: format!("aout1 = ain1 * {literal}\naout2 = ain2"),
            comments: String::new(),
        }],
    }
}

#[test]
fn a_rejected_pi_insert_cannot_be_retried_by_an_unrelated_subchannel_edit() {
    let (mut doc, mut live, startup) = start();
    let queue = live.queue();
    queue.activate_mixer(&startup);
    let master = doc.mixer_snapshot().channels.pop().unwrap().id;
    let kind = edit(&mut doc, constant(&master, "$M_PI"));
    assert!(!live.commit(&doc, kind));
    let mut attempted = false;
    queue
        .deliver_routing_with(pop(&queue), &Log::default(), |candidate, _| {
            attempted = true;
            assert_eq!(candidate.effect().processors.len(), 1);
            Err(DeliveryError::Rejected("Cannot prepare stock gain".into()))
        })
        .unwrap();
    assert!(attempted);
    assert!(
        queue
            .take_notice()
            .unwrap()
            .contains("Cannot prepare stock gain")
    );
    let kind = edit(&mut doc, MixerEdit::AddSubchannel {});
    assert!(!live.commit(&doc, kind));
    queue
        .deliver_routing_with(pop(&queue), &Log::default(), |_, _| {
            panic!("unrelated routing retried a rejected gain")
        })
        .unwrap();
    assert!(queue.take_notice().unwrap().contains("Restore"));
    {
        let state = queue.lock();
        assert!(state.audible_rack.as_ref().unwrap().processors.is_empty());
        assert_eq!(state.audible_graph.as_ref().unwrap().strips.len(), 2);
    }
    let room = doc.mixer_snapshot().channels[1].id.clone();
    let kind = edit(&mut doc, MixerEdit::RemoveSubchannel { target: room });
    assert!(!live.commit(&doc, kind));
    queue
        .deliver_routing_with(pop(&queue), &Log::default(), |_, _| {
            panic!("removing a Subchannel retried a rejected gain")
        })
        .unwrap();
    assert!(queue.take_notice().unwrap().contains("Restore"));
    let key = doc.mixer_snapshot().channels.last().unwrap().pre[0]
        .id
        .clone();
    let kind = edit(&mut doc, MixerEdit::RemoveEntry { target: key });
    assert!(!live.commit(&doc, kind));
    queue
        .deliver_routing_with(pop(&queue), &Log::default(), |candidate, _| {
            assert!(!candidate.gates_only() && candidate.effect().processors.is_empty());
            Ok(None)
        })
        .unwrap();
    assert_eq!(queue.take_notice(), None);
    let kind = edit(&mut doc, constant(&master, "$M_PI"));
    assert!(!live.commit(&doc, kind));
    let key = doc.mixer_snapshot().channels.last().unwrap().pre[0]
        .id
        .clone();
    installed(&queue, &[(key, 2, 0)]);
}

#[test]
fn a_stock_constant_can_be_undone_and_restored_after_an_unknown_macro_is_retracted() {
    let (doc, live, startup) = start();
    check_stock_constant(doc, live, startup);
}

#[test]
fn a_numeric_orchestra_override_uses_the_ordered_score_rack() {
    let (doc, live, startup) = pi_start();
    check_stock_constant(doc, live, startup);
}

fn pi_start() -> (ProjectDocument, Live, MixerStartup) {
    use blue_data::project::ProjectCodeField;
    let (mut doc, _, _) = start();
    let patch =
        doc.project_code_patch(ProjectCodeField::GlobalOrchestra, "#define M_PI #2#".into());
    doc.submit(ProjectOperation::ProjectCode(patch))
        .unwrap()
        .unwrap();
    let plan = Arc::new(doc.to_realtime_engine_plan().unwrap());
    let startup = MixerStartup::prepare(&doc, &plan).unwrap();
    let MixerStartup::Routing(layout, _, state) = &startup else {
        panic!("expected ordered routing");
    };
    assert!(layout.dynamic_owners().unwrap().supports_cold_placements());
    let live = Live::new(plan, state.as_ref().clone());
    (doc, live, startup)
}

#[test]
fn a_queued_insert_keeps_its_startup_source_when_the_definition_changes() {
    use blue_data::project::ProjectCodeField;
    for source in ["#define M_PI #3#", ""] {
        let (mut doc, mut live, startup) = pi_start();
        let queue = live.queue();
        queue.activate_mixer(&startup);
        let master = doc.mixer_snapshot().channels.pop().unwrap().id;
        let kind = edit(&mut doc, constant(&master, "$M_PI"));
        assert!(!live.commit(&doc, kind));
        let insert_revision = doc.revision();
        let patch = doc.project_code_patch(ProjectCodeField::GlobalOrchestra, source.into());
        let changed = doc
            .submit(ProjectOperation::ProjectCode(patch))
            .unwrap()
            .unwrap();
        assert!(live.commit(&doc, LiveEdit::Compiled));
        assert!(queue.take_notice().is_some());
        assert_eq!(queue.lock().pending.len(), 1);
        // The earlier committed gesture owns its ordered snapshot. A later
        // Global Orchestra edit cannot substitute a new constant in this pass.
        let update = pop(&queue);
        let owners = queue.lock().gate_owners.clone().unwrap();
        let mut attempted = false;
        queue
            .deliver_routing_with(update, &Log::default(), |mut candidate, desired| {
                attempted = true;
                assert_eq!(candidate.revision(), insert_revision);
                assert_eq!(
                    desired.load(std::sync::atomic::Ordering::Acquire),
                    insert_revision
                );
                candidate.resolve_dynamic(&owners, 256, 1024).unwrap();
                let (_, body) = candidate.effect().processors[0].cold_definition().unwrap();
                assert!(body.contains(" * $M_PI\n"));
                gain_receipt(insert_revision, 1)
            })
            .unwrap();
        assert!(attempted);
        let confirmed = queue.lock().audible_rack.clone().unwrap();
        assert_eq!(confirmed.processors.len(), 1);
        assert!(queue.lock().blocked_cold_inserts.is_some());
        doc.replay(&changed.inverse).unwrap();
        live.commit(&doc, LiveEdit::Compiled);
        assert_eq!(queue.lock().pending.len(), 1);
        queue
            .deliver_routing_with(pop(&queue), &Log::default(), |candidate, _| {
                assert!(!candidate.gates_only());
                assert_eq!(candidate.effect(), &confirmed);
                Ok(None)
            })
            .unwrap();
        assert_eq!(queue.lock().audible_rack.as_ref(), Some(&confirmed));
        assert!(queue.lock().blocked_cold_inserts.is_none());
    }
}

fn check_stock_constant(mut doc: ProjectDocument, mut live: Live, startup: MixerStartup) {
    let queue = live.queue();
    queue.activate_mixer(&startup);
    let master = doc.mixer_snapshot().channels.pop().unwrap().id;
    let patch = doc.mixer_patch(constant(&master, "$BLUE_UNPROVEN"));
    let bad = doc.submit(ProjectOperation::Mixer(patch)).unwrap().unwrap();
    assert!(live.commit(&doc, bad.inverse.live_edit().unwrap()));
    assert!(queue.take_notice().is_some());
    assert!(queue.lock().pending.is_empty());
    let removed = doc.replay(&bad.inverse).unwrap();
    assert!(!live.commit(&doc, removed.inverse.live_edit().unwrap()));
    installed(&queue, &[]);

    let patch = doc.mixer_patch(constant(&master, "$M_PI"));
    let added = doc.submit(ProjectOperation::Mixer(patch)).unwrap().unwrap();
    let key = doc.mixer_snapshot().channels.last().unwrap().pre[0]
        .id
        .clone();
    let site = [(key, 2, 0)];
    assert!(!live.commit(&doc, added.inverse.live_edit().unwrap()));
    assert!(
        queue
            .lock()
            .audible_rack
            .as_ref()
            .unwrap()
            .processors
            .is_empty()
    );
    installed(&queue, &site);
    let removed = doc.replay(&added.inverse).unwrap();
    assert!(!live.commit(&doc, removed.inverse.live_edit().unwrap()));
    installed(&queue, &[]);
    let restored = doc.replay(&removed.inverse).unwrap();
    assert!(!live.commit(&doc, restored.inverse.live_edit().unwrap()));
    installed(&queue, &site);
}

mod automated_gain;
mod manual_gain;
mod private_filter;
mod private_gain;
mod sample;
mod selector;

#[test]
fn stereo_low_pass_moves_as_one_processor_and_refuses_an_invalid_second_lane() {
    let (mut doc, mut live, startup) = start();
    let queue = live.queue();
    queue.activate_mixer(&startup);
    let [source, master] = doc.mixer_snapshot().channels.try_into().unwrap();
    let effect = |right: &str| EffectEdit::Definition {
        name: "Stereo filter".into(),
        inputs: 2,
        outputs: 2,
        modern: true,
        code: format!("aout1 butterlp ain1, 800\naout2 butterlp ain2, {right}"),
        comments: String::new(),
    };
    let action = MixerEdit::AddEffect {
        channel: master.id,
        tap: MixerTap::Pre,
        edits: vec![effect("250")],
    };
    let kind = edit(&mut doc, action);
    assert!(!live.commit(&doc, kind));
    let key = doc.mixer_snapshot().channels[1].pre[0].id.clone();
    let original = [(key.clone(), 2, 0)];
    installed(&queue, &original);
    let confirmed = queue.lock().audible_rack.clone().unwrap();
    let (kind, body) = confirmed.processors[0].cold_definition().unwrap();
    assert_eq!(kind, "blueRustMixerFilter");
    assert!(body.contains("butterlp gaBlueMixerColdIn1, 800"));
    assert!(body.contains("butterlp gaBlueMixerColdIn2, 250"));

    let patch = doc.mixer_patch(MixerEdit::MoveEntryTo {
        target: key.clone(),
        channel: source.id,
        tap: MixerTap::Post,
        index: 0,
    });
    let moved = doc.submit(ProjectOperation::Mixer(patch)).unwrap().unwrap();
    assert!(!live.commit(&doc, moved.inverse.live_edit().unwrap()));
    installed(&queue, &[(key.clone(), 1, 0)]);
    let back = doc.replay(&moved.inverse).unwrap();
    assert!(!live.commit(&doc, back.inverse.live_edit().unwrap()));
    installed(&queue, &original);

    let patch = doc.mixer_patch(MixerEdit::EditEffect {
        target: key,
        edits: vec![effect("0")],
    });
    let invalid = doc.submit(ProjectOperation::Mixer(patch)).unwrap().unwrap();
    assert!(live.commit(&doc, invalid.inverse.live_edit().unwrap()));
    assert!(queue.take_notice().is_some());
    assert!(queue.lock().pending.is_empty());
    assert_eq!(queue.lock().audible_rack.as_ref(), Some(&confirmed));
    let corrected = doc.replay(&invalid.inverse).unwrap();
    // Outside Master Post, editing the definition is a compiled edit.
    // Undo rechecks the current rack and does not reinstall the processor.
    assert_eq!(corrected.inverse.live_edit(), Some(LiveEdit::Compiled));
    recheck_compiled_rack(&mut live, &doc, &queue, &confirmed);
}

fn recheck_compiled_rack(
    live: &mut Live,
    doc: &ProjectDocument,
    queue: &Queue,
    confirmed: &LiveMixerCandidate,
) {
    assert!(live.commit(doc, LiveEdit::Compiled));
    assert_eq!(
        queue.take_notice().as_deref(),
        Some(crate::engine::live::DEFERRED)
    );
    let owners = queue.lock().gate_owners.clone().unwrap();
    let mut compared = false;
    queue
        .deliver_routing_with(pop(queue), &Log::default(), |mut candidate, _| {
            candidate.resolve_dynamic(&owners, 256, 1024).unwrap();
            assert_eq!(candidate.effect(), confirmed);
            assert!(!candidate.gates_only());
            compared = true;
            Ok(None)
        })
        .unwrap();
    assert!(compared);
    assert!(queue.lock().blocked_cold_inserts.is_none());
    assert_eq!(queue.lock().audible_rack.as_ref(), Some(confirmed));
    assert_eq!(queue.take_notice(), None);
}
