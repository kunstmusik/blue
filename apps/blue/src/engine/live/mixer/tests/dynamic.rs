//! Zero-return ordinary Score sessions. No native playback is required.
use super::*;
use crate::engine::live::{Delivery, Write};

pub(super) fn edit(doc: &mut ProjectDocument, edit: MixerEdit) -> LiveEdit {
    let action = ProjectOperation::Mixer(doc.mixer_patch(edit));
    doc.submit(action)
        .unwrap()
        .unwrap()
        .inverse
        .live_edit()
        .unwrap()
}

pub(super) fn start() -> (ProjectDocument, Live, MixerStartup) {
    start_with_panning(false)
}

pub(super) fn start_with_panning(panning: bool) -> (ProjectDocument, Live, MixerStartup) {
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
    if panning {
        edit(&mut doc, MixerEdit::SetPanningEnabled { enabled: true });
    }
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
fn ordinary_panned_tracks_keep_dry_routing_and_fixed_fallback_without_assuming_mono() {
    use blue_data::project::{CsdOptions, HostReply, HostRequest};

    let fixture = include_str!("../../../../../../../rust/fixtures/mixer-track-audio.blue");
    for mono in [true, false] {
        let channels = if mono { 1 } else { 2 };
        let xml = fixture.replace("<numChannels>1", &format!("<numChannels>{channels}"));
        let mut doc = ProjectDocument::default();
        assert!(doc.load_xml(&xml, "track.blue", "track").ok);
        let plan = doc
            .compile_playback_with_host(
                false,
                &Default::default(),
                CsdOptions {
                    emit_metering: true,
                },
                &mut |request| {
                    let HostRequest::Audio { path } = request else {
                        panic!("{request:?}")
                    };
                    Ok(HostReply::Audio {
                        channels: if path == "mono.wav" { channels } else { 2 },
                        path,
                        sample_rate: 44_100,
                        frames: 44_100,
                    })
                },
            )
            .unwrap();
        let mut startup = MixerStartup::prepare(&doc, &plan).unwrap();
        let MixerStartup::Routing(layout, Some(_), _) = &startup else {
            panic!("expected routed startup with a fixed fallback")
        };
        assert_eq!(
            layout.dynamic_owners().unwrap().supports_cold_placements(),
            mono
        );
        let mut attempts = 0;
        startup
            .admit(&Queue::default(), &Default::default(), |choice| {
                attempts += 1;
                match choice {
                    MixerStartup::Routing(..) => Err(EngineError::UnsupportedCapability("routing")),
                    MixerStartup::Effects(fixed) => {
                        assert!(fixed.matches_plan(&plan));
                        assert_eq!(
                            fixed.csd_text,
                            doc.prepare_dynamic_mixer_fallback(&plan).unwrap().csd_text
                        );
                        Ok(())
                    }
                }
            })
            .unwrap();
        assert_eq!(attempts, 2);
        assert!(matches!(startup, MixerStartup::Effects(_)));
    }
}

#[test]
fn a_preview_leaves_the_candidate_pending_and_cannot_grant_session_capacity() {
    let (mut doc, _, startup) = start();
    let MixerStartup::Routing(layout, ..) = startup else {
        unreachable!()
    };
    let owners = layout.dynamic_owners().unwrap();
    let source = doc.mixer_snapshot().channels[0].id.clone();
    edit(&mut doc, MixerEdit::AddSubchannel {});
    let room = doc.mixer_snapshot().channels[1].id.clone();
    edit(
        &mut doc,
        MixerEdit::AddSend {
            channel: source,
            tap: MixerTap::Pre,
            destination: room,
        },
    );
    let mut candidate = doc.live_mixer_routing_update(&layout).unwrap();
    let preview = preview_route(candidate.clone(), &owners).unwrap();
    assert!(preview.candidate.dynamic_routes_resolved());
    assert!(!candidate.dynamic_routes_resolved());
    let graph = preview.candidate.graph();
    assert_eq!(
        graph
            .strips
            .iter()
            .map(|strip| strip.role)
            .collect::<Vec<_>>(),
        [0, 1, 2]
    );
    assert_eq!(graph.sends[0].destination, graph.strips[1].slot);
    assert!(candidate.resolve_dynamic(&owners, 2, 1).is_err());
    assert!(candidate.resolve_dynamic(&owners, 3, 0).is_err());
    assert!(!candidate.dynamic_routes_resolved());
    let delivered = candidate.resolve_dynamic(&owners, 3, 1).unwrap();
    assert_eq!(candidate.graph(), graph);
    assert!(same_manual_controls(&delivered, &preview.owners));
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
            let MixerStartup::Routing(_, Some(fixed), _) = startup else {
                unreachable!()
            };
            queue.activate_mixer(&MixerStartup::Effects(fixed));
            assert!(queued_routes(&live).is_empty());
            assert!(queue.take_notice().unwrap().contains("next Play"));
        } else {
            let mut player = crate::engine::Player::default();
            queue.publish_notices(&mut player);
            assert!(player.log.lock().unwrap().has_mixer_warning());
            queue.activate_mixer(&startup);
            assert_eq!(queued_routes(&live), [(doc.revision(), true)]);
            let Some(Pending::Routing(update)) = queue.lock().pending.pop_front() else {
                panic!("missing admission");
            };
            queue
                .deliver_routing_with(update, &player.log, |candidate, _| {
                    gain_receipt(candidate.revision(), u64::from(candidate.revision()))
                })
                .unwrap();
            assert!(!player.log.lock().unwrap().has_mixer_warning());
            assert!(queue.lock().mixer_warning_resolved());
        }
    }
}

#[test]
fn a_confirmation_cannot_retire_a_newer_warning_or_a_grouped_restore() {
    let mut state = crate::engine::live::Desired::default();
    let mut log = crate::engine::output::LogTail::default();
    state.wait_for_mixer(8, "pending".into());
    log.mixer_waiting("pending".into());
    for older_or_partial in [7, 8] {
        state.confirm_mixer(older_or_partial, &mut log);
        assert!(log.has_mixer_warning());
        assert_eq!(state.notice.as_deref(), Some("pending"));
        assert!(!state.mixer_warning_resolved());
    }
    state.confirm_mixer(9, &mut log);
    assert!(!log.has_mixer_warning());
    assert!(state.notice.is_none());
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

fn panned_mute() -> (ProjectDocument, Live, String) {
    let xml = include_str!("../../../../../../../rust/fixtures/automation-gain.blue")
        .replace("<mixer>", r#"<mixer panningEnabled="true" panLawDb="-3">"#);
    let mut doc = ProjectDocument::default();
    assert!(doc.load_xml(&xml, "pan.blue", "pan").ok);
    let target = doc.mixer_snapshot().channels[0].id.clone();
    edit(
        &mut doc,
        MixerEdit::SetPanMode {
            target: target.clone(),
            mode: blue_data::project::MixerPanMode::DualPan,
        },
    );
    let plan = Arc::new(doc.to_realtime_engine_plan().unwrap());
    let startup = MixerStartup::prepare(&doc, &plan).unwrap();
    let MixerStartup::Routing(layout, _, state) = &startup else {
        panic!()
    };
    assert!(layout.is_dynamic());
    let mut live = Live::new(plan, state.as_ref().clone());
    live.ordinary_panners = true;
    live.queue().activate_mixer(&startup);
    mute(&mut doc, &mut live, &target, true);
    (doc, live, target)
}

#[test]
fn refused_routed_mute_fences_pan_boost_and_preview_until_a_confirmed_switch() {
    use crate::engine::live::Overlay;
    for same_drain in [false, true] {
        let (mut doc, mut live, target) = panned_mute();
        let queue = live.queue();
        let mut delivery = Delivery::default();
        let boost = |doc: &mut ProjectDocument, live: &mut Live| {
            let kind = edit(doc, MixerEdit::SetPanBoost { enabled: true });
            live.try_commit(doc, kind).unwrap();
        };
        if same_drain {
            boost(&mut doc, &mut live);
        }
        delivery
            .drain(&live.plan, &queue, |write| {
                let Write::Routing(update) = write else {
                    panic!("boost overtook the mute")
                };
                queue.deliver_routing_with(update, &Log::default(), |candidate, _| {
                    assert!(candidate.gates_only());
                    Err(DeliveryError::Rejected("mute declined".into()))
                })
            })
            .unwrap();
        assert!(queue.take_notice().unwrap().contains("mute declined"));
        if !same_drain {
            // Use a real compiled fader target while the source is still audible.
            let mut preview = doc.clone();
            edit(
                &mut preview,
                MixerEdit::SetChannelLevel {
                    target: target.clone(),
                    level: 3.,
                },
            );
            let next = live.project(&preview, queue.routing().as_deref()).unwrap();
            let value = live
                .state
                .update_to(&next)
                .unwrap()
                .values
                .into_iter()
                .find(|value| value.level)
                .unwrap();
            {
                let mut state = queue.lock();
                state.preview = Some(Overlay {
                    identity: Arc::new(()),
                    values: [(value.channel.clone(), value)].into(),
                    routed: Default::default(),
                    dynamic: None,
                });
                state.changed = true;
            }
            delivery
                .drain(&live.plan, &queue, |_| panic!("preview overtook mute"))
                .unwrap();
            boost(&mut doc, &mut live);
            delivery
                .drain(&live.plan, &queue, |_| panic!("boost overtook mute"))
                .unwrap();
        }
        let channel = "gk_blue_score_pan_boost";
        assert_eq!(delivery.declined[channel].value, 1.);
        assert!(!delivery.committed.contains_key(channel));
        // Undo the still-inaudible switch. Host confirmation of the original
        // open graph requires no native mutation.
        mute(&mut doc, &mut live, &target, false);
        delivery.settle(&live.plan, &queue).unwrap();
        assert!(queue.has_pending());
        assert!(!delivery.committed.contains_key(channel));
        delivery
            .drain(&live.plan, &queue, |write| {
                let Write::Routing(update) = write else {
                    panic!("premature gain")
                };
                queue.deliver_routing_with(update, &Log::default(), |candidate, _| {
                    assert!(candidate.gates_only());
                    Ok(None)
                })
            })
            .unwrap();
        let kind = edit(&mut doc, MixerEdit::SetChannelLevel { target, level: -3. });
        live.try_commit(&doc, kind).unwrap();
        delivery
            .drain(&live.plan, &queue, |write| {
                assert!(matches!(write, Write::Controls(_)));
                Ok(())
            })
            .unwrap();
        assert_eq!(delivery.committed[channel].value, 1.);
    }
}

#[test]
fn stale_or_retired_routing_cannot_release_a_refused_mute() {
    for retire in [false, true] {
        let (mut doc, mut live, target) = panned_mute();
        let queue = live.queue();
        let mut delivery = Delivery::default();
        delivery
            .drain(&live.plan, &queue, |write| {
                let Write::Routing(update) = write else {
                    panic!()
                };
                queue.deliver_routing_with(update, &Log::default(), |_, _| {
                    Err(DeliveryError::Rejected("mute declined".into()))
                })
            })
            .unwrap();
        let refused = doc.revision();
        mute(&mut doc, &mut live, &target, false);
        let kind = edit(&mut doc, MixerEdit::SetPanBoost { enabled: true });
        live.try_commit(&doc, kind).unwrap();
        delivery
            .drain(&live.plan, &queue, |write| {
                let Write::Routing(update) = write else {
                    panic!("late receipt released boost")
                };
                queue.deliver_routing_with(update, &Log::default(), |candidate, desired| {
                    if retire {
                        queue.finish_pass().unwrap();
                    } else {
                        desired.store(candidate.revision() + 1, Ordering::Release);
                    }
                    Ok(None)
                })
            })
            .unwrap();
        assert!(queue.lock().pending_switch.is_some_and(|r| r >= refused));
        assert!(delivery.committed.is_empty());
    }
}

#[test]
fn ambiguous_routed_mute_stops_before_the_boost() {
    let (mut doc, mut live, _) = panned_mute();
    let queue = live.queue();
    let kind = edit(&mut doc, MixerEdit::SetPanBoost { enabled: true });
    live.try_commit(&doc, kind).unwrap();
    let mut delivery = Delivery::default();
    let mut attempts = 0;
    let result = delivery.drain(&live.plan, &queue, |write| {
        let Write::Routing(update) = write else {
            panic!("unconfirmed gain")
        };
        queue.deliver_routing_with(update, &Log::default(), |_, _| {
            attempts += 1;
            Err(DeliveryError::Unresolved(EngineError::Timeout("mute")))
        })
    });
    assert!(result.is_err());
    assert_eq!(attempts, 1);
    assert!(delivery.committed.is_empty());
}

#[test]
fn refused_attenuation_allows_correction_after_a_blocked_unmute_but_not_a_mixed_switch() {
    for mixed in [false, true] {
        let (mut doc, mut live, source) = panned_mute();
        let queue = live.queue();
        let mut owners = queue.routing().unwrap().dynamic_owners().unwrap();
        let mut delivery = Delivery::default();
        let mut route = |delivery: &mut Delivery, live: &Live, blocked: bool| {
            let mut sent = false;
            delivery
                .drain(&live.plan, &queue, |write| {
                    let Write::Routing(update) = write else {
                        panic!("unexpected control")
                    };
                    queue.deliver_routing_with(update, &Log::default(), |mut candidate, _| {
                        sent = true;
                        let resolved = candidate.resolve_dynamic(&owners, 256, 1024);
                        if blocked {
                            return Err(DeliveryError::InvalidInput(
                                resolved.unwrap_err().to_string(),
                            ));
                        }
                        owners = resolved.unwrap();
                        gain_receipt(candidate.revision(), u64::from(candidate.revision()))
                    })
                })
                .unwrap();
            assert!(sent);
        };
        route(&mut delivery, &live, false);
        let level = |doc: &mut ProjectDocument, live: &mut Live, level| {
            let kind = edit(
                doc,
                MixerEdit::SetChannelLevel {
                    target: source.clone(),
                    level,
                },
            );
            live.try_commit(doc, kind).unwrap();
        };
        level(&mut doc, &mut live, -6.);
        delivery
            .drain(&live.plan, &queue, |write| {
                assert!(matches!(write, Write::Controls(_)));
                Err(DeliveryError::Rejected("attenuation declined".into()))
            })
            .unwrap();
        assert!(delivery.held_back);
        if mixed {
            // Fold the Master close into the same publication as the source opening.
            let target = doc.mixer_snapshot().channels.pop().unwrap().id;
            edit(
                &mut doc,
                MixerEdit::SetChannelGates {
                    target,
                    muted: Some(true),
                    solo: None,
                },
            );
        }
        mute(&mut doc, &mut live, &source, false);
        route(&mut delivery, &live, true);
        assert_eq!(queue.lock().pending_switch.is_some(), mixed);
        level(&mut doc, &mut live, -9.);
        let mut writes = vec![];
        delivery
            .drain(&live.plan, &queue, |write| {
                let Write::Controls(values) = write else {
                    panic!("unexpected gate")
                };
                writes.extend(values.into_iter().map(|(_, value)| value));
                Ok(())
            })
            .unwrap();
        if mixed {
            assert!(writes.is_empty());
            assert!(delivery.held_back);
        } else {
            assert_eq!(writes, [-9.]);
            assert!(!delivery.held_back);
            mute(&mut doc, &mut live, &source, true);
            route(&mut delivery, &live, false);
            mute(&mut doc, &mut live, &source, false);
            route(&mut delivery, &live, false);
            assert_eq!(
                queue.lock().audible_graph.as_ref().unwrap().strips[0].gate,
                1.
            );
        }
    }
}

#[test]
fn a_pending_mute_defers_mixer_automation_creation_edits_and_handoff() {
    use blue_data::project::AutomationEdit;
    for installed in [false, true] {
        let (mut doc, mut live, source) = panned_mute();
        let queue = live.queue();
        let mut delivery = Delivery::default();
        let control = live
            .plan
            .controls
            .iter()
            .find(|c| c.parameter_id == "study-gain")
            .unwrap();
        let (owner, id, channel) = (
            control.owner.clone(),
            control.parameter_id.clone(),
            control.channel.clone(),
        );
        let lane = |doc: &mut ProjectDocument, live: &mut Live, op| {
            let patch = doc.automation_patch(doc.automation_snapshot().layers[0].id.clone(), op);
            doc.submit(ProjectOperation::Automation(patch))
                .unwrap()
                .unwrap();
            live.try_commit(doc, LiveEdit::Automation).unwrap();
        };
        let assign = || AutomationEdit::Assign {
            owner: owner.clone(),
            id: id.clone(),
            enable: true,
        };
        if installed {
            // Confirm the opening and curve before the failed mute.
            mute(&mut doc, &mut live, &source, false);
            lane(&mut doc, &mut live, assign());
            delivery
                .drain(&live.plan, &queue, |write| match write {
                    Write::Routing(update) => {
                        queue.deliver_routing_with(update, &Log::default(), |candidate, _| {
                            gain_receipt(candidate.revision(), 1)
                        })
                    }
                    Write::Create(_) => Ok(()),
                    _ => panic!("expected switch and assignment"),
                })
                .unwrap();
            assert!(delivery.lane(&live.plan, &channel).0);
            mute(&mut doc, &mut live, &source, true);
        }
        delivery
            .drain(&live.plan, &queue, |write| {
                let Write::Routing(update) = write else {
                    panic!()
                };
                queue.deliver_routing_with(update, &Log::default(), |_, _| {
                    Err(DeliveryError::Rejected("mute declined".into()))
                })
            })
            .unwrap();
        assert!(queue.lock().pending_switch.is_some());
        let edits = if installed {
            vec![
                AutomationEdit::DeletePoint {
                    owner: owner.clone(),
                    id: id.clone(),
                    index: 3,
                },
                AutomationEdit::DeletePoint {
                    owner: owner.clone(),
                    id: id.clone(),
                    index: 2,
                },
                AutomationEdit::DeletePoint {
                    owner: owner.clone(),
                    id: id.clone(),
                    index: 1,
                },
                AutomationEdit::Remove {
                    owner: owner.clone(),
                    id: id.clone(),
                },
            ]
        } else {
            vec![assign()]
        };
        for op in edits {
            lane(&mut doc, &mut live, op);
            queue.take_notice();
            delivery
                .drain(&live.plan, &queue, |_| panic!("automation overtook mute"))
                .unwrap();
            assert!(queue.take_notice().unwrap().contains("deferred"));
            assert_eq!(delivery.lane(&live.plan, &channel).0, installed);
            assert!(!delivery.committed.contains_key(&channel));
            assert!(!delivery.unknown.contains(&channel));
        }
    }
}

#[test]
fn shared_refusal_survives_partial_gate_confirmation_until_the_graph_recovers() {
    let mut feedback = SharedRouteFeedback::default();
    let refused = DeliveryError::Rejected("graph declined".into());
    assert!(feedback.report(4, false, Some(&refused)));
    assert!(feedback.report(5, true, None));
    let warning = feedback.notice.take().unwrap();
    assert!(warning.contains("graph declined"));
    assert!(warning.contains("turn Project Audio off"));
    assert!(!warning.contains("Play again"));
    assert!(feedback.report(6, false, None));
    assert!(feedback.notice.take().unwrap().contains("confirmed"));
    assert!(feedback.report(4, false, Some(&refused)));
    assert!(feedback.notice.is_none());

    assert!(feedback.report(7, true, Some(&refused)));
    assert!(feedback.report(8, true, None));
    assert!(feedback.notice.take().unwrap().contains("confirmed"));
}

#[test]
fn shared_route_undo_clears_rejection_but_another_owner_never_receives_it() {
    for replace_owner in [false, true] {
        let (mut doc, mut live, startup) = start();
        let queue = live.queue();
        let MixerStartup::Routing(layout, ..) = &startup else {
            unreachable!()
        };
        queue.activate_routing(layout);
        let patch = doc.mixer_patch(MixerEdit::AddSubchannel {});
        let change = doc.submit(ProjectOperation::Mixer(patch)).unwrap().unwrap();
        assert!(!live.commit(&doc, change.inverse.live_edit().unwrap()));
        let pop = || match queue.lock().pending.pop_front().unwrap() {
            Pending::Routing(update) => update,
            _ => panic!("expected a routing proposal"),
        };
        let log = Log::default();
        queue
            .deliver_routing_with(pop(), &log, |_, _| {
                if replace_owner {
                    queue.finish_pass().unwrap();
                    queue.activate_routing(&Arc::new(layout.as_ref().clone()));
                }
                Err(DeliveryError::Rejected("shared route declined".into()))
            })
            .unwrap();
        if replace_owner {
            assert!(queue.take_notice().is_none());
            continue;
        }
        let notice = queue.take_notice().unwrap();
        assert!(notice.contains("shared route declined"));
        assert!(notice.contains("turn Project Audio off"));
        assert!(queue.take_notice().is_none());
        log.lock()
            .unwrap()
            .mixer_waiting("Earlier placement pending".into());
        let undo = doc.replay(&change.inverse).unwrap();
        assert!(!live.commit(&doc, undo.inverse.live_edit().unwrap()));
        queue
            .deliver_routing_with(pop(), &log, |_, _| Ok(None))
            .unwrap();
        assert!(!log.lock().unwrap().has_mixer_warning());
        assert!(queue.take_notice().unwrap().contains("confirmed"));
        assert!(queue.take_notice().is_none());
        queue.check().unwrap();
    }
}
