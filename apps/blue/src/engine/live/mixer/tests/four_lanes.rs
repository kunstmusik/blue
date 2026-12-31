//! Fixed Score admission and queue behavior without a running engine.
use super::dynamic::edit;
use super::*;
use crate::engine::live::{Delivery, Write};

#[test]
fn four_lane_saved_owners_require_an_enabled_startup_rack() {
    let mut source = routed_gain_study(4);
    let channel = source.mixer_snapshot().channels.pop().unwrap().id;
    edit(
        &mut source,
        MixerEdit::AddEffect {
            channel,
            tap: MixerTap::Post,
            edits: vec![EffectEdit::Definition {
                name: "Quad".into(),
                inputs: 4,
                outputs: 4,
                modern: true,
                code: "aout1 = ain1\naout2 = ain2\naout3 = ain3 * 0.5\naout4 = ain4 * -1".into(),
                comments: String::new(),
            }],
        },
    );
    let xml = source.project().unwrap().checked_save_xml().unwrap();
    let mut doc = ProjectDocument::default();
    assert!(doc.load_xml(&xml, "saved.blue", "quad-reopen").ok);
    let id = doc.mixer_snapshot().channels.pop().unwrap().post[0]
        .id
        .clone();
    let prepare = |doc: &ProjectDocument| {
        let plan = doc.to_realtime_engine_plan().unwrap();
        MixerStartup::prepare(doc, &plan)
    };
    let Some(MixerStartup::Routing(layout, None, _)) = prepare(&doc) else {
        panic!("expected fixed routing after reopen");
    };
    assert_eq!(layout.output_channels(), 4);
    assert_eq!(layout.initial().processors[0].key, id);
    edit(
        &mut doc,
        MixerEdit::SetEntryEnabled {
            target: id,
            enabled: false,
        },
    );
    // This is a supported change during the run. A fresh start with a
    // bypassed definition must use stock playback, without a partial bank.
    let update = doc.live_mixer_routing_update(&layout).unwrap();
    assert!(!update.effect().processors[0].enabled);
    assert!(prepare(&doc).is_none());
}

#[test]
fn four_lane_refusal_returns_to_stock_without_trying_a_stereo_rack() {
    let mut doc = routed_gain_study(4);
    let plan = Arc::new(doc.to_realtime_engine_plan().unwrap());
    let mut startup = MixerStartup::prepare(&doc, &plan).unwrap();
    let mut live = Live::new(plan.clone(), plan.live_state(&doc).unwrap());
    let queue = live.queue();
    queue.await_mixer();
    let mut attempts = 0;
    let result = startup.admit::<()>(&queue, &Default::default(), |choice| {
        attempts += 1;
        let MixerStartup::Routing(layout, None, _) = choice else {
            panic!("unexpected stereo fallback");
        };
        assert_eq!(layout.output_channels(), 4);
        assert!(!layout.is_dynamic());
        assert!(layout.matches_plan(&plan));
        Err(EngineError::UnsupportedCapability("routing"))
    });
    assert!(matches!(result, Err(EngineError::UnsupportedCapability(_))));
    assert_eq!(attempts, 1);
    queue.abandon_mixer();
    let [source, room, _] = doc.mixer_snapshot().channels.try_into().unwrap();
    let kind = edit(
        &mut doc,
        MixerEdit::SetOutput {
            target: source.id,
            destination: room.id,
        },
    );
    assert!(live.commit(&doc, kind));
    assert!(queue.take_notice().is_some());
    assert!(queued_routes(&live).is_empty());
}

#[test]
fn four_lane_controls_keep_independent_faders_in_order_across_a_gate() {
    let mut doc = routed_gain_study(4);
    let plan = Arc::new(doc.to_realtime_engine_plan().unwrap());
    let startup = MixerStartup::prepare(&doc, &plan).unwrap();
    let MixerStartup::Routing(_, None, state) = &startup else {
        panic!("expected dry routing");
    };
    let mut live = Live::new(plan.clone(), state.as_ref().clone());
    let queue = live.queue();
    queue.activate_mixer(&startup);
    let [source, room, _] = doc.mixer_snapshot().channels.try_into().unwrap();
    let level = |target, level| MixerEdit::SetChannelLevel { target, level };
    for action in [
        level(source.id.clone(), -12.),
        MixerEdit::SetChannelGates {
            target: source.id,
            muted: Some(true),
            solo: None,
        },
        level(room.id, -3.),
    ] {
        let kind = edit(&mut doc, action);
        assert!(!live.commit(&doc, kind));
    }
    let mut levels = Vec::new();
    let mut writes = Vec::new();
    Delivery::default()
        .drain(&plan, &queue, |write| {
            match write {
                Write::Controls(values) => {
                    assert_eq!(values.len(), 1);
                    levels.push(values[0].0.clone());
                    writes.push(values[0].1);
                }
                Write::Routing(update) => {
                    assert_eq!(update.layout.output_channels(), 4);
                    let graph = update
                        .document
                        .live_mixer_routing_candidate(&update.layout)
                        .unwrap();
                    writes.push(graph.strips[0].gate);
                }
                _ => panic!("unexpected write"),
            }
            Ok(())
        })
        .unwrap();
    assert_eq!(writes, [-12., 0., -3.]);
    assert_eq!(levels.len(), 2);
    assert_ne!(levels[0], levels[1]);
}

#[test]
fn a_stereo_insert_cannot_replace_the_confirmed_four_lane_graph() {
    for newer_notice in [false, true] {
        let mut doc = routed_gain_study(4);
        let plan = Arc::new(doc.to_realtime_engine_plan().unwrap());
        let startup = MixerStartup::prepare(&doc, &plan).unwrap();
        let MixerStartup::Routing(layout, None, state) = &startup else {
            panic!("expected dry routing");
        };
        let mut live = Live::new(plan.clone(), state.as_ref().clone());
        let queue = live.queue();
        queue.activate_mixer(&startup);
        let before = queue.lock().audible_graph.clone().unwrap();
        let master = doc.mixer_snapshot().channels.pop().unwrap();
        let kind = edit(
            &mut doc,
            MixerEdit::AddEffect {
                channel: master.id,
                tap: MixerTap::Post,
                edits: vec![EffectEdit::Definition {
                    name: "Stereo".into(),
                    inputs: 2,
                    outputs: 2,
                    modern: false,
                    code: "aout1 = ain1\naout2 = ain2".into(),
                    comments: String::new(),
                }],
            },
        );
        assert!(doc.live_mixer_routing_update(layout).is_err());
        assert!(
            doc.to_realtime_engine_plan()
                .expect_err("width mismatch")
                .to_string()
                .contains("widths must match")
        );
        live.commit(&doc, kind);
        let revision = doc.revision();
        if newer_notice {
            queue
                .lock()
                .wait_for_mixer(revision + 1, "Later edit".to_owned());
        }
        Delivery::default()
            .drain(&plan, &queue, |write| {
                let Write::Routing(update) = write else {
                    panic!("unexpected processor write");
                };
                queue.deliver_routing_with(update, &Log::default(), |_, _| {
                    panic!("unsupported insert")
                })
            })
            .unwrap();
        let Some(crate::engine::live::DeliveryNotice::MixerWaiting(text)) = queue.take_delivery()
        else {
            panic!("refused edit displaced the Mixer or lost the pending notice");
        };
        if newer_notice {
            assert_eq!(text, "Later edit");
            assert_eq!(queue.lock().waits, revision + 1);
        } else {
            assert!(text.contains("4 inputs and 4 outputs"));
            assert_eq!(queue.lock().waits, revision);
        }
        assert_eq!(queue.lock().audible_graph.as_ref(), Some(&before));
    }
}

#[test]
fn meter_binding_uses_four_outputs_and_the_compiled_strip_order() {
    use crate::project::PlaybackSnapshot;
    let doc = routed_gain_study(4);
    let compiled = PlaybackSnapshot::for_test(doc.clone(), true)
        .compile(Default::default(), Default::default());
    let meter = compiled.meter_layout.unwrap();
    assert_eq!(meter.nchnls(), 4);
    let strips = doc.mixer_snapshot().channels;
    assert_eq!(meter.strips().len(), strips.len());
    for (meter, strip) in meter.strips().iter().zip(strips) {
        assert_eq!(meter.strip_id, strip.id);
    }
    let MixerStartup::Routing(layout, None, _) = compiled.mixer.unwrap() else {
        panic!("expected fixed four-output routing");
    };
    assert!(layout.matches_plan(&compiled.result.unwrap()));
}

#[test]
fn a_mute_queued_while_starting_precedes_a_gain_increase() {
    for incompatible in [false, true] {
        let mut doc = routed_gain_study(4);
        let plan = Arc::new(doc.to_realtime_engine_plan().unwrap());
        let startup = MixerStartup::prepare(&doc, &plan).unwrap();
        let mut live = Live::new(plan.clone(), plan.live_state(&doc).unwrap());
        let queue = live.queue();
        queue.await_mixer();
        let [source, _, master] = doc.mixer_snapshot().channels.try_into().unwrap();
        mute(&mut doc, &mut live, &source.id, true);
        let kind = edit(
            &mut doc,
            MixerEdit::SetChannelLevel {
                target: source.id,
                level: 3.,
            },
        );
        live.try_commit(&doc, kind).unwrap();
        if incompatible {
            let kind = edit(
                &mut doc,
                MixerEdit::AddEffect {
                    channel: master.id,
                    tap: MixerTap::Post,
                    edits: vec![EffectEdit::Definition {
                        name: "Stereo".into(),
                        inputs: 2,
                        outputs: 2,
                        modern: true,
                        code: "aout1 = ain1\naout2 = ain2".into(),
                        comments: String::new(),
                    }],
                },
            );
            live.commit(&doc, kind);
        }
        queue.activate_mixer(&startup);
        let mut writes = vec![];
        Delivery::default()
            .drain(&plan, &queue, |write| match write {
                Write::Routing(update) => {
                    queue.deliver_routing_with(update, &Log::default(), |candidate, _| {
                        assert_eq!(candidate.graph().strips[0].gate, 0.);
                        let first = writes.is_empty();
                        writes.push(0.);
                        if first {
                            gain_receipt(candidate.revision(), 1)
                        } else {
                            Ok(None)
                        }
                    })
                }
                Write::Controls(values) => {
                    writes.push(values[0].1);
                    Ok(())
                }
                _ => panic!("unexpected gate writer"),
            })
            .unwrap();
        assert!(
            writes.starts_with(&[0., 3.]),
            "incompatible={incompatible}, sent {writes:?}"
        );
    }
}

#[test]
fn failed_mute_holds_levels_until_the_host_confirms_a_correction() {
    let mut doc = routed_gain_study(4);
    let plan = Arc::new(doc.to_realtime_engine_plan().unwrap());
    let startup = MixerStartup::prepare(&doc, &plan).unwrap();
    let mut live = Live::new(plan.clone(), plan.live_state(&doc).unwrap());
    let queue = live.queue();
    queue.activate_mixer(&startup);
    let target = doc.mixer_snapshot().channels[0].id.clone();
    mute(&mut doc, &mut live, &target, true);
    let kind = edit(
        &mut doc,
        MixerEdit::SetChannelLevel {
            target: target.clone(),
            level: 3.,
        },
    );
    live.try_commit(&doc, kind).unwrap();
    let mut delivery = Delivery::default();
    let mut attempts = 0;
    delivery
        .drain(&plan, &queue, |write| {
            let Write::Routing(update) = write else {
                panic!("gain escaped a rejected mute")
            };
            queue.deliver_routing_with(update, &Log::default(), |candidate, _| {
                attempts += 1;
                assert_eq!(candidate.graph().strips[0].gate, 0.);
                Err(DeliveryError::Rejected("mute declined".into()))
            })
        })
        .unwrap();
    assert_eq!(attempts, 1);
    assert!(queue.lock().pending_switch.is_some());
    mute(&mut doc, &mut live, &target, false);
    delivery
        .drain(&plan, &queue, |write| {
            let Write::Routing(update) = write else {
                panic!("premature gain")
            };
            queue.deliver_routing_with(update, &Log::default(), |candidate, _| {
                assert_eq!(candidate.graph().strips[0].gate, 1.);
                Ok(None)
            })
        })
        .unwrap();
    assert!(queue.lock().pending_switch.is_none());
    let kind = edit(&mut doc, MixerEdit::SetChannelLevel { target, level: -3. });
    live.try_commit(&doc, kind).unwrap();
    let mut sent = vec![];
    delivery
        .drain(&plan, &queue, |write| {
            let Write::Controls(levels) = write else {
                panic!("unexpected correction")
            };
            sent.push(levels[0].1);
            Ok(())
        })
        .unwrap();
    assert_eq!(sent, [-3.]);
}

#[test]
fn coalescing_cannot_move_a_mute_past_an_intervening_level() {
    let mut doc = routed_gain_study(4);
    let plan = Arc::new(doc.to_realtime_engine_plan().unwrap());
    let startup = MixerStartup::prepare(&doc, &plan).unwrap();
    let mut live = Live::new(plan.clone(), plan.live_state(&doc).unwrap());
    let queue = live.queue();
    queue.activate_mixer(&startup);
    let [source, room, master] = doc.mixer_snapshot().channels.try_into().unwrap();
    mute(&mut doc, &mut live, &source.id, true);
    for action in [
        MixerEdit::SetOutput {
            target: source.id.clone(),
            destination: room.id,
        },
        MixerEdit::SetChannelLevel {
            target: source.id,
            level: 3.,
        },
    ] {
        let kind = edit(&mut doc, action);
        live.try_commit(&doc, kind).unwrap();
    }
    for muted in [true, false, true] {
        mute(&mut doc, &mut live, &master.id, muted);
    }
    let mut attempts = 0;
    let mut closed = false;
    let mut levels = Vec::new();
    Delivery::default()
        .drain(&plan, &queue, |write| match write {
            Write::Routing(update) => {
                queue.deliver_routing_with(update, &Log::default(), |candidate, _| {
                    attempts += 1;
                    assert_eq!(candidate.graph().strips[0].gate, 0.);
                    if attempts == 1 {
                        Err(DeliveryError::Rejected("declined first closure".into()))
                    } else {
                        closed = true;
                        gain_receipt(candidate.revision(), attempts - 1)
                    }
                })
            }
            Write::Controls(values) => {
                assert!(closed, "gain passed an unconfirmed closure");
                levels.extend(values.iter().map(|value| value.1));
                Ok(())
            }
            _ => panic!("unexpected writer"),
        })
        .unwrap();
    assert!(closed);
    assert_eq!(levels, [3.]);
}
