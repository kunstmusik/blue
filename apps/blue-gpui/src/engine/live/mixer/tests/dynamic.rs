//! Zero-return ordinary Score sessions. No native playback is required.
use super::*;
use crate::engine::live::{Delivery, Write};

fn edit(doc: &mut ProjectDocument, edit: MixerEdit) -> LiveEdit {
    let action = ProjectOperation::Mixer(doc.mixer_patch(edit));
    doc.submit(action)
        .unwrap()
        .unwrap()
        .inverse
        .live_edit()
        .unwrap()
}

fn start() -> (ProjectDocument, Live, MixerStartup) {
    let fixture = include_str!("../../../../../../../rust/fixtures/live-terminal-return.blue");
    let mut doc = ProjectDocument::default();
    assert!(doc.load_xml(fixture, "dynamic.blue", "dynamic").ok);
    let [source, room, _] = doc.mixer_snapshot().channels.try_into().unwrap();
    edit(
        &mut doc,
        MixerEdit::RemoveEntry {
            target: source.post[0].id.clone(),
        },
    );
    edit(&mut doc, MixerEdit::RemoveSubchannel { target: room.id });
    let plan = Arc::new(doc.to_realtime_engine_plan().unwrap());
    let startup = MixerStartup::prepare(&doc, &plan).unwrap();
    let MixerStartup::Routing(layout, _, state) = &startup else {
        panic!("expected dynamic routing")
    };
    assert!(layout.is_dynamic());
    let live = Live::new(plan, state.as_ref().clone());
    (doc, live, startup)
}

#[test]
fn fresh_levels_share_the_topology_while_compiled_levels_remain_barriers() {
    let (mut doc, mut live, startup) = start();
    let queue = live.queue();
    queue.activate_mixer(&startup);
    let source = doc.mixer_snapshot().channels[0].id.clone();
    let kind = edit(&mut doc, MixerEdit::AddSubchannel {});
    assert_eq!(kind, LiveEdit::MixerStructure);
    assert!(!live.commit(&doc, kind));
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
    let level = |target, level| MixerEdit::SetChannelLevel { target, level };
    for action in [level(room.clone(), -9.), level(source, -6.)] {
        let kind = edit(&mut doc, action);
        assert!(!live.commit(&doc, kind));
    }
    for n in 0..6 {
        mute(&mut doc, &mut live, &room, n % 2 == 0);
    }
    assert!(queue.take_notice().is_none());
    let mut writes = Vec::new();
    let MixerStartup::Routing(layout, ..) = &startup else {
        unreachable!()
    };
    let mut owners = layout.dynamic_owners().unwrap();
    let mut compiled_writes = 0;
    Delivery::default()
        .drain(&live.plan, &queue, |write| match write {
            Write::Routing(update) => {
                queue.deliver_routing_with(update, &Log::default(), |mut candidate, _| {
                    assert!(candidate.is_dynamic());
                    owners = candidate.resolve_dynamic(&owners, 256, 1024).unwrap();
                    let graph = candidate.graph();
                    writes.push((
                        graph.sends.len(),
                        graph.strips[1].level_db,
                        graph.strips[1].gate,
                    ));
                    gain_receipt(candidate.revision(), u64::from(candidate.revision()))
                })
            }
            Write::Controls(values) => {
                compiled_writes += 1;
                assert_eq!(values.len(), 1);
                assert_eq!(values[0].1, -6.);
                assert_eq!(writes.len(), 3);
                Ok(())
            }
            _ => panic!("an ordinal escaped as a compiled control"),
        })
        .unwrap();
    assert_eq!(compiled_writes, 1);
    assert_eq!(writes.len(), 9);
    assert_eq!(writes[0].0, 0);
    assert_eq!(writes[1].0, 1);
    assert_eq!(writes[2], (1, -9., 1.));
    for (n, &(_, _, gate)) in writes[3..].iter().enumerate() {
        assert_eq!(gate, (n % 2) as f64);
    }
    assert!(queue.take_applied_routed().is_none());
}

#[test]
fn blocked_or_stale_graphs_never_publish_or_claim_the_new_return() {
    for stale in [true, false] {
        let (mut doc, mut live, startup) = start();
        let queue = live.queue();
        queue.activate_mixer(&startup);
        let initial = queue.lock().audible_graph.clone();
        let kind = edit(&mut doc, MixerEdit::AddSubchannel {});
        assert!(!live.commit(&doc, kind));
        let Some(Pending::Routing(mut update)) = queue.lock().pending.pop_front() else {
            panic!("expected route proposal");
        };
        if stale {
            update.desired.store(doc.revision() + 1, Ordering::Release);
        } else {
            update.block_open = true;
        }
        queue
            .deliver_routing_with(update, &Log::default(), |_, _| panic!("unauthorized graph"))
            .unwrap();
        assert_eq!(queue.lock().audible_graph, initial);
        if stale {
            assert!(queue.take_notice().is_none());
        } else {
            assert!(queue.take_notice().unwrap().contains("was not applied"));
        }
    }
}

#[test]
fn admission_keeps_the_newest_graph_without_losing_fixed_fallback_feedback() {
    for fallback in [false, true] {
        let (mut doc, mut live, startup) = start();
        let queue = live.queue();
        queue.await_mixer();
        let kind = edit(&mut doc, MixerEdit::AddSubchannel {});
        assert!(live.commit(&doc, kind));
        if fallback {
            let MixerStartup::Routing(_, fixed, _) = startup else {
                unreachable!()
            };
            queue.activate_mixer(&MixerStartup::Effects(fixed));
            assert!(queued_routes(&live).is_empty());
            assert!(queue.take_notice().unwrap().contains("next Play"));
        } else {
            queue.activate_mixer(&startup);
            assert_eq!(queued_routes(&live), [(doc.revision(), true)]);
        }
    }
}

#[test]
fn equal_routes_on_different_document_keys_are_distinct() {
    let (mut doc, live, startup) = start();
    let MixerStartup::Routing(layout, ..) = startup else {
        unreachable!()
    };
    let queue = live.queue();
    edit(&mut doc, MixerEdit::AddSubchannel {});
    let before = routes(&queue, &layout, &doc).unwrap();
    let target = doc.mixer_snapshot().channels[1].id.clone();
    edit(&mut doc, MixerEdit::RemoveSubchannel { target });
    edit(&mut doc, MixerEdit::AddSubchannel {});
    let after = routes(&queue, &layout, &doc).unwrap();
    assert_eq!(before.graph, after.graph);
    assert!(!same_routes(&before, &after));
}

#[test]
fn later_routes_retain_a_master_post_insert() {
    let (mut doc, mut live, startup) = start();
    let queue = live.queue();
    queue.activate_mixer(&startup);
    let master = doc.mixer_snapshot().channels.pop().unwrap().id;
    let kind = edit(
        &mut doc,
        MixerEdit::AddEffect {
            channel: master,
            tap: MixerTap::Post,
            edits: vec![EffectEdit::Definition {
                name: "Stereo processor".into(),
                inputs: 2,
                outputs: 2,
                modern: false,
                code: "aout1 = ain1 * 0.25\naout2 = ain2 * 0.5".into(),
                comments: String::new(),
            }],
        },
    );
    assert!(!live.commit(&doc, kind));
    let kind = edit(&mut doc, MixerEdit::AddSubchannel {});
    assert!(!live.commit(&doc, kind));
    let mut owners = vec![];
    Delivery::default()
        .drain(&live.plan, &queue, |write| {
            let Write::Routing(update) = write else {
                panic!("expected rack and routing proposal")
            };
            queue.deliver_routing_with(update, &Log::default(), |candidate, _| {
                owners.push(candidate.effect().processors[0].key.clone());
                gain_receipt(candidate.revision(), u64::from(candidate.revision()))
            })
        })
        .unwrap();
    assert_eq!(owners.len(), 2);
    assert_eq!(owners[0], owners[1]);
}

#[test]
fn preparation_catch_up_publishes_attenuation_before_the_opening_across_admission() {
    for during_projection in [false, true] {
        let (mut doc, mut live, startup) = start();
        let queue = live.queue();
        queue.await_mixer();
        let target = doc.mixer_snapshot().channels[0].id.clone();
        edit(
            &mut doc,
            MixerEdit::SetChannelGates {
                target: target.clone(),
                muted: Some(true),
                solo: None,
            },
        );
        // keep_edit collapses all preparation changes into Compiled.
        live.try_commit(&doc, LiveEdit::Compiled).unwrap();
        if !during_projection {
            queue.activate_mixer(&startup);
        }
        let mut events = Vec::new();
        let mut delivery = Delivery::default();
        let mut drain = |live: &Live| {
            delivery
                .drain(&live.plan, &queue, |write| match write {
                    Write::Controls(values) => {
                        assert_eq!(values.len(), 1);
                        assert_eq!(values[0].1, -9.);
                        events.push("attenuate");
                        Ok(())
                    }
                    Write::Routing(update) => {
                        queue.deliver_routing_with(update, &Log::default(), |candidate, _| {
                            events.push(if candidate.graph().strips[0].gate == 0. {
                                "close"
                            } else {
                                "open"
                            });
                            gain_receipt(candidate.revision(), u64::from(candidate.revision()))
                        })
                    }
                    _ => panic!("admitted routing owns the gates"),
                })
                .unwrap()
        };
        if !during_projection {
            drain(&live);
        }
        edit(
            &mut doc,
            MixerEdit::SetChannelLevel {
                target: target.clone(),
                level: -9.,
            },
        );
        edit(
            &mut doc,
            MixerEdit::SetChannelGates {
                target,
                muted: Some(false),
                solo: None,
            },
        );
        // Reproduce the worker completing between the optimistic routing
        // snapshot and publication of this revision without timing sleeps.
        let observed = queue.routing();
        if during_projection {
            assert!(observed.is_none());
            queue.activate_mixer(&startup);
        }
        live.try_commit_with_routing(&doc, LiveEdit::Compiled, observed)
            .unwrap();
        drain(&live);
        assert_eq!(events, ["close", "attenuate", "open"]);
    }
}

#[test]
fn deferred_panning_or_refused_attenuation_still_allows_mute_on_the_confirmed_bus() {
    for (deferred, admitted) in [(true, true), (false, true), (false, false)] {
        let (mut doc, mut live, startup) = start();
        let queue = live.queue();
        if admitted {
            queue.activate_mixer(&startup);
        } else {
            queue.await_mixer();
        }
        let MixerStartup::Routing(layout, ..) = &startup else {
            unreachable!()
        };
        let mut owners = layout.dynamic_owners().unwrap();
        let target = doc.mixer_snapshot().channels[0].id.clone();
        let kind = edit(
            &mut doc,
            if deferred {
                MixerEdit::SetPanningEnabled { enabled: true }
            } else {
                MixerEdit::SetChannelLevel {
                    target: target.clone(),
                    level: -6.,
                }
            },
        );
        assert_eq!(live.commit(&doc, kind), deferred);
        queue.take_notice();
        mute(&mut doc, &mut live, &target, true);
        if !admitted {
            queue.activate_mixer(&startup);
        }
        let mut rejected = false;
        let mut closed = false;
        Delivery::default()
            .drain(&live.plan, &queue, |write| match write {
                Write::Controls(_) => {
                    assert!(!deferred);
                    rejected = true;
                    Err(DeliveryError::Rejected("test refusal".into()))
                }
                Write::Routing(update) => {
                    assert_eq!(update.block_open, rejected);
                    queue.deliver_routing_with(update, &Log::default(), |mut candidate, _| {
                        assert!(candidate.gates_only());
                        owners = candidate.resolve_dynamic(&owners, 256, 1024).unwrap();
                        assert_eq!(candidate.graph().strips[0].gate, 0.);
                        closed = true;
                        gain_receipt(candidate.revision(), 1)
                    })
                }
                _ => panic!("unexpected delivery"),
            })
            .unwrap();
        assert_eq!(rejected, !deferred);
        assert!(closed);
    }
}

#[test]
fn preparation_mute_precedes_a_later_gain_even_when_panning_is_deferred() {
    for admitted in [false, true] {
        let (mut doc, mut live, startup) = start();
        let queue = live.queue();
        let MixerStartup::Routing(layout, ..) = &startup else {
            unreachable!()
        };
        let mut owners = layout.dynamic_owners().unwrap();
        queue.await_mixer();
        if admitted {
            queue.activate_mixer(&startup);
        }
        let target = doc.mixer_snapshot().channels[0].id.clone();
        edit(&mut doc, MixerEdit::SetPanningEnabled { enabled: true });
        edit(
            &mut doc,
            MixerEdit::SetChannelGates {
                target: target.clone(),
                muted: Some(true),
                solo: None,
            },
        );
        live.try_commit(&doc, LiveEdit::Compiled).unwrap();
        edit(&mut doc, MixerEdit::SetChannelLevel { target, level: 3. });
        live.try_commit(&doc, LiveEdit::Manual).unwrap();
        if !admitted {
            queue.activate_mixer(&startup);
        }
        let mut closed = false;
        let mut raised = false;
        Delivery::default()
            .drain(&live.plan, &queue, |write| match write {
                Write::Routing(update) => {
                    queue.deliver_routing_with(update, &Log::default(), |mut candidate, _| {
                        assert!(candidate.gates_only());
                        owners = candidate.resolve_dynamic(&owners, 256, 1024).unwrap();
                        assert_eq!(candidate.graph().strips[0].gate, 0.);
                        closed = true;
                        gain_receipt(candidate.revision(), 1)
                    })
                }
                Write::Controls(values) => {
                    assert!(closed, "gain overtook mute, admitted={admitted}");
                    assert_eq!(values[0].1, 3.);
                    raised = true;
                    Ok(())
                }
                _ => panic!("only the admitted owner can publish gates"),
            })
            .unwrap();
        assert!(closed && raised);
    }
}

#[test]
fn a_merged_final_mute_keeps_the_last_slot_in_the_admission_queue() {
    let (mut doc, mut live, startup) = start();
    let queue = live.queue();
    queue.await_mixer();
    let kind = edit(&mut doc, MixerEdit::SetExtraRenderTime { beats: 2. });
    live.try_commit(&doc, kind).unwrap();
    let source = doc.mixer_snapshot().channels[0].id.clone();
    for n in 0..127 {
        let kind = edit(
            &mut doc,
            MixerEdit::SetChannelLevel {
                target: source.clone(),
                level: -3. - (n % 2) as f64,
            },
        );
        live.try_commit(&doc, kind).unwrap();
    }
    assert_eq!(queue.lock().pending.len(), 127);
    mute(&mut doc, &mut live, &source, true);
    queue.activate_mixer(&startup);
    assert_eq!(queue.lock().pending.len(), 128);
    assert_eq!(queued_routes(&live), [(doc.revision(), true)]);
}
