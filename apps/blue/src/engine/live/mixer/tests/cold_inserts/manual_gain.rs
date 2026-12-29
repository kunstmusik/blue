//! A committed widget edit publishes an ordered Score image. It cannot use
//! the compiled controls of a processor that was absent at startup.
use super::*;
use crate::engine::live::{Delivery, Write};
use blue_data::project::BsbEdit;

fn inserted() -> (ProjectDocument, Live, String) {
    let (doc, live, key) = paste(true);
    accept(&live.queue(), &key, 0.75, true);
    (doc, live, key)
}

fn paste(enabled: bool) -> (ProjectDocument, Live, String) {
    let (mut doc, mut live, startup) = start();
    live.queue().activate_mixer(&startup);
    let key = add(&mut doc, &mut live, enabled);
    (doc, live, key)
}

fn add(doc: &mut ProjectDocument, live: &mut Live, enabled: bool) -> String {
    let mut xml =
        include_str!("../../../../../../../../rust/fixtures/mixer-insert-study.blue").to_owned();
    // The manual owner admits no private opcodes.
    while let Some(start) = xml.find("<opcodeList>") {
        let end = xml[start..].find("</opcodeList>").unwrap() + start + "</opcodeList>".len();
        xml.replace_range(start..end, "");
    }
    let mut source = ProjectDocument::default();
    assert!(source.load_xml(&xml, "study.blue", "study").ok);
    let post = source.mixer_snapshot().channels.pop().unwrap().post[0]
        .id
        .clone();
    if !enabled {
        edit(
            &mut source,
            MixerEdit::SetEntryEnabled {
                target: post.clone(),
                enabled,
            },
        );
    }
    let copy = source.copy_effect(&post).unwrap();
    let channel = doc.mixer_snapshot().channels.pop().unwrap().id;
    let paste = MixerEdit::PasteEffect {
        channel,
        tap: MixerTap::Post,
        after: None,
        effect: doc.detached_effect_transfer(&copy.xml()).unwrap(),
    };
    let kind = edit(doc, paste);
    live.commit(doc, kind);
    doc.mixer_snapshot().channels.pop().unwrap().post[0]
        .id
        .clone()
}

fn knob(doc: &ProjectDocument, key: &str, value: f64) -> MixerEdit {
    let widget = doc.effect_snapshot(key).unwrap().interface.widgets[1]
        .id
        .clone();
    MixerEdit::EditEffect {
        target: key.into(),
        edits: vec![EffectEdit::Widget {
            edit: BsbEdit::SetValue { widget, value },
        }],
    }
}

fn accept(queue: &Queue, key: &str, value: f64, enabled: bool) {
    queue
        .deliver_routing_with(pop(queue), &Log::default(), |candidate, _| {
            let [processor] = candidate.effect().processors.as_slice() else {
                panic!("expected the sole installed gain")
            };
            assert_eq!(processor.key, key);
            assert_eq!(processor.enabled, enabled);
            assert_eq!(
                candidate.cold_manual_gain(),
                Some((processor.binding.as_ref().unwrap(), value))
            );
            gain_receipt(candidate.revision(), u64::from(candidate.revision()))
        })
        .unwrap();
    assert_eq!(queue.take_notice(), None);
    let state = queue.lock();
    let confirmed = state.gate_owners.as_ref().unwrap();
    let installed = &state.audible_rack.as_ref().unwrap().processors[0];
    assert_eq!(installed.key, key);
    assert_eq!(installed.enabled, enabled);
    assert_eq!(
        confirmed.cold_manual_gain(),
        Some((installed.binding.as_ref().unwrap(), value))
    );
}

#[test]
fn a_committed_knob_and_its_undo_remain_ordered_even_before_the_first_receipt() {
    let (mut doc, mut live, key) = inserted();
    let queue = live.queue();
    let change = doc
        .submit(ProjectOperation::Mixer(
            doc.mixer_patch(knob(&doc, &key, 0.25)),
        ))
        .unwrap()
        .unwrap();
    let kind = change.inverse.live_edit().unwrap();
    assert_eq!(kind, LiveEdit::Manual);
    assert!(!live.commit(&doc, kind));
    let undo = doc.replay(&change.inverse).unwrap();
    assert!(!live.commit(&doc, undo.inverse.live_edit().unwrap()));
    accept(&queue, &key, 0.25, true);
    accept(&queue, &key, 0.75, true);
    assert!(queue.lock().pending.is_empty());
}

#[test]
fn a_disabled_paste_does_not_spend_a_token_or_fence_its_first_enable() {
    let (mut doc, mut live, key) = paste(false);
    let queue = live.queue();
    queue
        .deliver_routing_with(pop(&queue), &Log::default(), |candidate, _| {
            assert!(candidate.effect().processors.is_empty());
            assert!(candidate.cold_manual_gain().is_none());
            Ok(None)
        })
        .unwrap();
    assert!(queue.take_notice().is_some());
    assert!(
        queue
            .lock()
            .gate_owners
            .as_ref()
            .unwrap()
            .cold_manual_gain()
            .is_none()
    );
    assert!(queue.lock().cold_delivery_refusal.is_none());
    let kind = edit(
        &mut doc,
        MixerEdit::SetEntryEnabled {
            target: key.clone(),
            enabled: true,
        },
    );
    assert!(!live.commit(&doc, kind));
    accept(&queue, &key, 0.75, true);
}

#[test]
fn a_bypassed_edit_waits_for_reenable_even_when_bypass_is_still_in_flight() {
    let (mut doc, mut live, key) = inserted();
    let queue = live.queue();
    let switch = |enabled| MixerEdit::SetEntryEnabled {
        target: key.clone(),
        enabled,
    };
    let kind = edit(&mut doc, switch(false));
    assert!(!live.commit(&doc, kind));
    let update = knob(&doc, &key, 0.25);
    let kind = edit(&mut doc, update);
    assert!(!live.commit(&doc, kind));
    accept(&queue, &key, 0.75, false);
    queue
        .deliver_routing_with(pop(&queue), &Log::default(), |candidate, _| {
            assert_eq!(candidate.cold_manual_gain().unwrap().1, 0.75);
            assert!(!candidate.effect().processors[0].enabled);
            Ok(None)
        })
        .unwrap();
    // Do not drain the deferred notice before the re-enable receipt.
    assert!(queue.lock().cold_delivery_refusal.is_none());
    let kind = edit(&mut doc, switch(true));
    assert!(!live.commit(&doc, kind));
    accept(&queue, &key, 0.25, true);
}

#[test]
fn a_declined_value_cannot_ride_the_next_publication_until_undo() {
    let (mut doc, mut live, key) = inserted();
    let queue = live.queue();
    let change = doc
        .submit(ProjectOperation::Mixer(
            doc.mixer_patch(knob(&doc, &key, 0.25)),
        ))
        .unwrap()
        .unwrap();
    assert!(!live.commit(&doc, change.inverse.live_edit().unwrap()));
    queue
        .deliver_routing_with(pop(&queue), &Log::default(), |_, _| {
            Err(DeliveryError::Rejected("declined".into()))
        })
        .unwrap();
    assert!(queue.take_notice().unwrap().contains("not applied"));
    let failed_at = doc.revision();
    let patch = doc.mixer_patch(MixerEdit::SetEntryEnabled {
        target: key.clone(),
        enabled: false,
    });
    let bypass = doc.submit(ProjectOperation::Mixer(patch)).unwrap().unwrap();
    assert!(!live.commit(&doc, bypass.inverse.live_edit().unwrap()));
    queue
        .deliver_routing_with(pop(&queue), &Log::default(), |_, _| {
            panic!("a refused value crossed bypass")
        })
        .unwrap();
    assert!(queue.take_notice().is_some());
    {
        let state = queue.lock();
        assert_eq!(
            state
                .gate_owners
                .as_ref()
                .unwrap()
                .cold_manual_gain()
                .unwrap()
                .1,
            0.75
        );
        assert!(state.cold_delivery_refusal.unwrap() >= failed_at);
    }
    let undo = doc.replay(&bypass.inverse).unwrap();
    assert!(!live.commit(&doc, undo.inverse.live_edit().unwrap()));
    queue
        .deliver_routing_with(pop(&queue), &Log::default(), |_, _| {
            panic!("a refused value crossed a bypass Undo")
        })
        .unwrap();
    assert!(queue.take_notice().is_some());
    let restored = doc.replay(&change.inverse).unwrap();
    assert!(!live.commit(&doc, restored.inverse.live_edit().unwrap()));
    queue
        .deliver_routing_with(pop(&queue), &Log::default(), |candidate, _| {
            assert_eq!(candidate.cold_manual_gain().unwrap().1, 0.75);
            Ok(None)
        })
        .unwrap();
    assert!(queue.lock().cold_delivery_refusal.is_none());
    let redo = doc.replay(&restored.inverse).unwrap();
    assert!(!live.commit(&doc, redo.inverse.live_edit().unwrap()));
    accept(&queue, &key, 0.25, true);
}

#[test]
fn an_incomplete_or_mismatched_knob_receipt_cannot_advance_its_owner() {
    for reply in [None, Some(false), Some(true)] {
        let (mut doc, mut live, key) = inserted();
        let queue = live.queue();
        let before = queue.lock().gate_owners.clone().unwrap();
        let update = knob(&doc, &key, 0.25);
        let kind = edit(&mut doc, update);
        assert!(!live.commit(&doc, kind));
        let outcome = queue.deliver_routing_with(pop(&queue), &Log::default(), |candidate, _| {
            let Some(retained_rack) = reply else {
                return Ok(None);
            };
            let mut receipt = gain_receipt(candidate.revision(), 2)?.unwrap();
            receipt.retained_rack = retained_rack;
            if !retained_rack {
                receipt.revision -= 1;
            }
            Ok(Some(receipt))
        });
        assert!(matches!(outcome, Err(DeliveryError::Unresolved(_))));
        assert!(Arc::ptr_eq(
            queue.lock().gate_owners.as_ref().unwrap(),
            &before
        ));
    }
}

fn with_send() -> (ProjectDocument, Live, MixerStartup) {
    startup_with_send(MixerTap::Post)
}

fn startup_with_send(tap: MixerTap) -> (ProjectDocument, Live, MixerStartup) {
    let mut doc = ProjectDocument::default();
    let xml = include_str!("../../../../../../../../rust/fixtures/live-terminal-return.blue")
        .replace(
            "<outChannel>Room</outChannel>",
            "<outChannel>Master</outChannel>",
        );
    assert!(doc.load_xml(&xml, "send.blue", "send").ok);
    if tap == MixerTap::Post {
        edit(&mut doc, MixerEdit::AddSubchannel {});
    } else {
        let target = doc.mixer_snapshot().channels[0].post[0].id.clone();
        edit(
            &mut doc,
            MixerEdit::MoveEntry {
                target,
                tap,
                index: 0,
            },
        );
    }
    let plan = Arc::new(doc.to_realtime_engine_plan().unwrap());
    let startup = MixerStartup::prepare(&doc, &plan).unwrap();
    let MixerStartup::Routing(layout, _, state) = &startup else {
        panic!("expected routed Score")
    };
    assert!(layout.dynamic_owners().unwrap().supports_cold_placements());
    let live = Live::new(plan, state.as_ref().clone());
    (doc, live, startup)
}

#[test]
fn a_folded_startup_mute_and_send_survive_a_disabled_paste() {
    let (mut doc, mut live, startup) = with_send();
    let queue = live.queue();
    await_routing(&mut live, &startup);
    let key = add(&mut doc, &mut live, false);
    let target = doc.mixer_snapshot().channels[0].id.clone();
    edit(
        &mut doc,
        MixerEdit::SetChannelGates {
            target,
            muted: Some(true),
            solo: None,
        },
    );
    live.commit(&doc, LiveEdit::Compiled);
    queue.activate_mixer(&startup);
    let mut saw_mute = false;
    Delivery::default()
        .drain(&live.plan, &queue, |write| match write {
            Write::Controls(_) => Ok(()),
            Write::Routing(update) => {
                queue.deliver_routing_with(update, &Log::default(), |candidate, _| {
                    if !candidate.gates_only() {
                        assert!(candidate.effect().processors.is_empty());
                        assert_eq!(candidate.graph().sends[0].amount, 0.25);
                        assert_eq!(candidate.graph().strips[0].gate, 0.);
                        saw_mute = true;
                    }
                    gain_receipt(candidate.revision(), u64::from(candidate.revision()))
                })
            }
            _ => panic!("expected only startup controls and routes"),
        })
        .unwrap();
    assert!(saw_mute);
    assert_eq!(
        queue.lock().audible_graph.as_ref().unwrap().strips[0].gate,
        0.
    );
    assert!(queue.lock().cold_delivery_refusal.is_none());
    let kind = edit(
        &mut doc,
        MixerEdit::SetEntryEnabled {
            target: key.clone(),
            enabled: true,
        },
    );
    assert!(!live.commit(&doc, kind));
    accept(&queue, &key, 0.75, true);
}

#[test]
fn a_lower_send_reaches_the_bypassed_graph_before_the_knob_can_open() {
    let (mut doc, mut live, startup) = with_send();
    let queue = live.queue();
    queue.activate_mixer(&startup);
    let key = add(&mut doc, &mut live, true);
    accept(&queue, &key, 0.75, true);
    let toggle = |enabled| MixerEdit::SetEntryEnabled {
        target: key.clone(),
        enabled,
    };
    let kind = edit(&mut doc, toggle(false));
    assert!(!live.commit(&doc, kind));
    accept(&queue, &key, 0.75, false);
    let tweak = knob(&doc, &key, 0.25);
    let target = doc.mixer_snapshot().channels[0].post[0].id.clone();
    for (action, amount) in [
        (tweak, 0.25),
        (
            MixerEdit::SetSendAmount {
                target,
                amount: 0.125,
            },
            0.125,
        ),
    ] {
        let kind = edit(&mut doc, action);
        assert!(!live.commit(&doc, kind));
        queue
            .deliver_routing_with(pop(&queue), &Log::default(), |candidate, _| {
                assert_eq!(candidate.cold_manual_gain().unwrap().1, 0.75);
                assert!(!candidate.effect().processors[0].enabled);
                assert_eq!(candidate.graph().sends[0].amount, amount);
                if amount == 0.25 {
                    Ok(None)
                } else {
                    gain_receipt(candidate.revision(), u64::from(candidate.revision()))
                }
            })
            .unwrap();
        assert_eq!(
            queue.lock().audible_graph.as_ref().unwrap().sends[0].amount,
            amount
        );
        assert!(queue.take_notice().unwrap().contains("enabled"));
    }
    for muted in [true, false] {
        let target = doc.mixer_snapshot().channels[0].id.clone();
        let kind = edit(
            &mut doc,
            MixerEdit::SetChannelGates {
                target,
                muted: Some(muted),
                solo: None,
            },
        );
        assert!(!live.commit(&doc, kind));
        let before = queue.lock().gate_owners.clone().unwrap();
        queue
            .deliver_routing_with(pop(&queue), &Log::default(), |mut candidate, _| {
                assert!(candidate.gates_only());
                let confirmed = candidate.resolve_dynamic(&before, 256, 1024).unwrap();
                assert_eq!(confirmed.cold_manual_gain(), before.cold_manual_gain());
                assert_eq!(
                    candidate.graph().strips[0].gate,
                    if muted { 0. } else { 1. }
                );
                gain_receipt(candidate.revision(), u64::from(candidate.revision()))
            })
            .unwrap();
        assert_eq!(
            queue.lock().audible_graph.as_ref().unwrap().strips[0].gate,
            if muted { 0. } else { 1. }
        );
    }
    let kind = edit(&mut doc, toggle(true));
    assert!(!live.commit(&doc, kind));
    accept(&queue, &key, 0.25, true);
    assert_eq!(
        queue.lock().audible_graph.as_ref().unwrap().sends[0].amount,
        0.125
    );
}

#[test]
fn an_authored_gain_and_a_rack_receipt_do_not_grant_preview_without_a_host_handle() {
    let (doc, live, key) = inserted();
    let queue = live.queue();
    let owners = queue.lock().gate_owners.clone().unwrap();
    let (binding, amount) = owners.cold_manual_gain().unwrap();
    let id = binding.parameter_id();
    assert_eq!(
        live.state.manual_gain_preview(&key, id, 0.2),
        Some((binding, amount))
    );
    queue.lock().dynamic_pending = false;
    let mut player = crate::engine::Player::default();
    player.enable_preview_test(&doc);
    player.live = Some(live);
    assert!(
        player
            .preview(
                doc.document_id(),
                doc.revision(),
                vec![(key, id.into(), 0.2)]
            )
            .is_none()
    );
    assert!(queue.lock().preview.is_none());
}

#[test]
fn a_surviving_gain_hands_its_preview_to_the_same_adoption() {
    let (mut doc, mut live, key) = inserted();
    let queue = live.queue();
    let owners = queue.lock().gate_owners.clone().unwrap();
    let (binding, _) = owners.cold_manual_gain().unwrap();
    let layout = queue.routing().unwrap();
    let unchanged = doc.live_mixer_routing_update(&layout).unwrap();
    assert!(carries_gain(&unchanged, &key, binding));
    let change = knob(&doc, &key, 0.25);
    let mute = MixerEdit::SetChannelGates {
        target: doc.mixer_snapshot().channels[0].id.clone(),
        muted: Some(true),
        solo: None,
    };
    let bypass = MixerEdit::SetEntryEnabled {
        target: key.clone(),
        enabled: false,
    };
    let remove = MixerEdit::RemoveEntry {
        target: key.clone(),
    };
    for (edit_kind, carries) in [
        (change, true),
        (mute, true),
        (bypass, false),
        (remove, false),
    ] {
        let kind = edit(&mut doc, edit_kind);
        assert!(!live.commit(&doc, kind));
        let mut published = false;
        queue
            .deliver_routing_with(pop(&queue), &Log::default(), |candidate, _| {
                published = true;
                assert_eq!(carries_gain(&candidate, &key, binding), carries);
                if candidate.retain_effect() {
                    // A gate-only image carries the entire confirmed rack.
                    // The host resolves the actual queued ports itself.
                    assert!(candidate.gates_only());
                } else {
                    assert!(!carries_gain(&candidate, "unrelated", binding));
                }
                gain_receipt(candidate.revision(), u64::from(candidate.revision()))
            })
            .unwrap();
        assert!(published);
    }
}

#[test]
fn a_refused_gate_and_its_no_op_undo_keep_the_current_preview_binding() {
    // (owner, current token). Both enabled owners rotate on publication.
    let receipt = |previous, gates, next| {
        gains_after_receipt(previous, gates, next, |a: &(u8, u8), b| a.0 == b.0)
    };
    let both = vec![(1, 1), (2, 2)];
    for gate in [true, false] {
        let refused = receipt(both.clone(), gate, None);
        assert_eq!(refused, both);
        let undone = receipt(refused, true, Some(both.clone()));
        assert_eq!(undone, both);
    }
    let rotated = vec![(2, 3), (1, 4)];
    assert_eq!(receipt(both.clone(), true, Some(rotated.clone())), rotated);
    let bypassed = receipt(both, false, Some(vec![(2, 3)]));
    let refreshed = receipt(bypassed, true, Some(rotated.clone()));
    assert_eq!(refreshed, [(2, 3)]);
    let revoked = receipt(refreshed, true, Some(vec![]));
    assert!(receipt(revoked, true, Some(rotated.clone())).is_empty());
    assert_eq!(receipt(Vec::new(), false, Some(rotated.clone())), rotated);
}

#[test]
fn duplicate_gains_require_separate_committed_images_for_each_knob() {
    let (mut doc, mut live, first) = inserted();
    let queue = live.queue();
    let layout = queue.routing().unwrap();
    let kind = edit(
        &mut doc,
        MixerEdit::DuplicateEffect {
            target: first.clone(),
        },
    );
    assert!(!live.commit(&doc, kind));
    queue
        .deliver_routing_with(pop(&queue), &Log::default(), |candidate, _| {
            assert_eq!(candidate.cold_manual_gains().len(), 2);
            gain_receipt(candidate.revision(), 2)
        })
        .unwrap();
    assert_eq!(queue.take_notice(), None);
    let owners = queue.lock().gate_owners.clone().unwrap();
    let gains = owners.cold_manual_gains();
    let [(a, left, x), (b, right, y)] = gains[..] else {
        panic!("expected two adopted gains");
    };
    assert_eq!(a, first);
    assert_ne!(a, b);
    assert_ne!(left.parameter_id(), right.parameter_id());
    assert_eq!((x, y), (0.75, 0.75));
    let before = routes(&queue, &layout, &doc).unwrap();
    let update = knob(&doc, b, 0.25);
    let kind = edit(&mut doc, update);
    let after = routes(&queue, &layout, &doc).unwrap();
    assert!(!same_routes(&before, &after));
    assert!(!live.commit(&doc, kind));
    queue
        .deliver_routing_with(pop(&queue), &Log::default(), |candidate, _| {
            // A preview on the unchanged sibling must also be carried to
            // the host. It must not receive a separate restore first.
            assert!(carries_gain(&candidate, a, left));
            assert!(!carries_gain(&candidate, a, right));
            assert!(!carries_gain(&candidate, b, left));
            assert!(carries_gain(&candidate, b, right));
            Err(DeliveryError::Rejected("declined sibling".into()))
        })
        .unwrap();
    assert!(queue.take_notice().is_some());
    assert_eq!(
        queue
            .lock()
            .gate_owners
            .as_ref()
            .unwrap()
            .cold_manual_gains(),
        gains
    );
    let restore = knob(&doc, b, 0.75);
    let kind = edit(&mut doc, restore);
    assert!(!live.commit(&doc, kind));
    queue
        .deliver_routing_with(pop(&queue), &Log::default(), |_, _| Ok(None))
        .unwrap();
    assert!(queue.lock().cold_delivery_refusal.is_none());
    let update = knob(&doc, a, 0.5);
    let kind = edit(&mut doc, update);
    assert!(!live.commit(&doc, kind));
    queue
        .deliver_routing_with(pop(&queue), &Log::default(), |candidate, _| {
            assert!(carries_gain(&candidate, a, left));
            assert!(carries_gain(&candidate, b, right));
            gain_receipt(candidate.revision(), 3)
        })
        .unwrap();
    assert_eq!(
        queue
            .lock()
            .gate_owners
            .as_ref()
            .unwrap()
            .cold_manual_gains(),
        [(a, left, 0.5), (b, right, y)]
    );
}

#[test]
fn an_installed_gain_crossing_a_send_keeps_each_placement_barrier_and_binding() {
    let (mut doc, mut live, startup) = startup_with_send(MixerTap::Pre);
    let queue = live.queue();
    queue.activate_mixer(&startup);
    let key = add(&mut doc, &mut live, true);
    accept(&queue, &key, 0.75, true);
    let binding = queue
        .lock()
        .gate_owners
        .as_ref()
        .unwrap()
        .cold_manual_gain()
        .unwrap()
        .0
        .clone();
    let source = doc.mixer_snapshot().channels[0].id.clone();
    let kind = edit(
        &mut doc,
        MixerEdit::MoveEntryTo {
            target: key.clone(),
            channel: source,
            tap: MixerTap::Pre,
            index: 0,
        },
    );
    assert!(!live.commit(&doc, kind));
    accept(&queue, &key, 0.75, true);

    let across = MixerEdit::MoveEntry {
        target: key.clone(),
        tap: MixerTap::Pre,
        index: 2,
    };
    let change = doc
        .submit(ProjectOperation::Mixer(doc.mixer_patch(across)))
        .unwrap()
        .unwrap();
    let MixerStartup::Routing(layout, ..) = &startup else {
        unreachable!()
    };
    let after = routes(&queue, layout, &doc).unwrap();
    {
        let state = queue.lock();
        let before = state.routed_queued.as_ref().unwrap();
        assert_eq!(before.graph, after.graph);
        assert_eq!(before.rack, after.rack);
        assert_eq!(before.manual_gain_values, after.manual_gain_values);
        assert!(!same_routes(before, &after));
    }
    // Queue both history actions before the worker sees the move.
    assert!(!live.commit(&doc, change.inverse.live_edit().unwrap()));
    let undo = doc.replay(&change.inverse).unwrap();
    assert!(!live.commit(&doc, undo.inverse.live_edit().unwrap()));
    let redo = doc.replay(&undo.inverse).unwrap();
    assert!(!live.commit(&doc, redo.inverse.live_edit().unwrap()));
    for offset in [1, 0, 1] {
        accept(&queue, &key, 0.75, true);
        let state = queue.lock();
        let owners = state.gate_owners.as_ref().unwrap();
        assert_eq!(owners.cold_manual_gain(), Some((&binding, 0.75)));
        assert_eq!(owners.cold_placements(), [(key.clone(), 0, offset)]);
    }
    let tweak = knob(&doc, &key, 0.25);
    let kind = edit(&mut doc, tweak);
    assert!(!live.commit(&doc, kind));
    accept(&queue, &key, 0.25, true);
    assert!(queue.lock().pending.is_empty());
}
