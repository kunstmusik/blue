//! Exercise the real shared writer admission and delayed launch queue without audio.
mod pair;
use super::*;
use crate::test_support::saved_shared_send;
use blue_data::project::{MixerEdit, MixerTap, ProjectOperation};

fn reopen(tap: MixerTap) -> ProjectDocument {
    let xml = dry_shared_xml().replace(r#"<track name="First" uniqueId="first"/>"#,
        r#"<track name="First" uniqueId="first"><soundObject type="blue.soundObject.GenericScore">
        <startTime>0</startTime><subjectiveDuration>4</subjectiveDuration><timeBehavior>2</timeBehavior>
        <score>i1 0 3.9 440 0.12</score></soundObject></track>"#);
    let mut doc = ProjectDocument::default();
    assert!(
        doc.load_xml(&saved_shared_send(&xml, tap), "saved.blue", "reopened")
            .ok
    );
    doc
}

#[test]
fn score_and_clips_agree_on_saved_send_owners_and_require_the_original_meter_and_gate_layout() {
    for tap in [MixerTap::Pre, MixerTap::Post] {
        let doc = reopen(tap);
        let strips = doc.mixer_snapshot().channels;
        let entry = strips[0].pre.first().or(strips[0].post.first()).unwrap();
        let send = entry.send.as_ref().unwrap();
        assert_eq!(send.amount, 0.375);
        for emit_metering in [false, true] {
            let ordinary = blue_host::compile_playback_observed(
                &doc,
                &Default::default(),
                blue_data::project::CsdOptions { emit_metering },
            )
            .0
            .unwrap();
            let (score, plan) = prepare_mixer_clips(&doc, emit_metering, &Arc::default()).unwrap();
            assert!(!score.events.is_empty());
            let (from_score, _) = score_routing(&doc, &ordinary, &score, &plan).unwrap();
            let (from_clips, _) = shared_routing(&doc, &score, &plan).unwrap().unwrap();
            for layout in [from_score, from_clips] {
                assert!(layout.matches_shared_startup_layout(&doc));
                assert_eq!(layout.graph.sends[0].amount, send.amount);
                let owners = layout.dynamic_owners().unwrap();
                let [saved] = owners.controls() else {
                    panic!("only the Send uses a route handle")
                };
                assert_eq!(saved.owner, entry.id);
                assert_eq!(saved.parameter_id, send.parameter_id);
                assert_eq!(saved.amount, send.amount);
            }
            let mut wrong = ordinary.clone();
            wrong
                .playback
                .mixer_gate_bindings
                .as_mut()
                .unwrap()
                .gates
                .swap(0, 1);
            assert!(matches!(
                score_routing(&doc, &wrong, &score, &plan),
                Err(LauncherError::Unavailable(_))
            ));
            if emit_metering {
                let mut wrong = ordinary.clone();
                assert!(wrong.playback.meter_binding_map.take().is_some());
                assert!(matches!(
                    score_routing(&doc, &wrong, &score, &plan),
                    Err(LauncherError::Unavailable(_))
                ));
            }
        }
    }
}

#[test]
fn delayed_saved_send_amount_uses_one_route_and_never_installs_an_added_strip() {
    for after_ready in [false, true] {
        for added in [false, true] {
            let mut doc = reopen(MixerTap::Post);
            let (score, plan) = doc.prepare_clips(false, Default::default()).unwrap();
            let state = plan.live_state(&doc).unwrap();
            let route = shared_routing(&doc, &score, &plan).unwrap().unwrap();
            let (mut player, ready, _performer) = starting(&doc);
            let queue = crate::engine::live::Queue::default();
            let handle = player.server.as_ref().unwrap().launcher.as_ref().unwrap();
            let hand_over = HandOver {
                ready,
                unheard: handle.unheard.clone(),
            };
            let publish = || {
                hand_over
                    .publish(Arc::new(plan), state, queue.clone(), Some(route))
                    .unwrap()
            };
            let edit = |doc: &mut ProjectDocument, edit| {
                doc.submit(ProjectOperation::Mixer(doc.mixer_patch(edit)))
                    .unwrap()
                    .unwrap()
            };
            let [source, room, _] = doc.mixer_snapshot().channels.try_into().unwrap();
            let amount = |amount| MixerEdit::SetSendAmount {
                target: source.post[0].id.clone(),
                amount,
            };
            edit(&mut doc, amount(0.625));
            let extra = added.then(|| edit(&mut doc, MixerEdit::AddSubchannel {}));
            if after_ready {
                publish();
                player.advance_live_input_revision(
                    &doc,
                    if added {
                        StartupEdit::Layout
                    } else {
                        StartupEdit::Controls
                    },
                );
            } else {
                player.advance_live_input_revision(
                    &doc,
                    if added {
                        StartupEdit::Layout
                    } else {
                        StartupEdit::Controls
                    },
                );
                publish();
            }
            player.adopt_live_input();
            if let Some(extra) = extra {
                assert!(!queue.has_pending());
                assert!(queue.take_notice().is_some());
                let fader = edit(
                    &mut doc,
                    MixerEdit::SetChannelLevel {
                        target: room.id,
                        level: -12.,
                    },
                );
                player.reconcile(Some((&doc, fader.inverse.live_edit().unwrap())));
                let (values, routes, curves) = player.take_written();
                assert_eq!((values.len(), routes, curves), (1, 0, 0));
                assert_eq!(values[0].1, -12.);
                let change = edit(&mut doc, amount(0.25));
                player.reconcile(Some((&doc, change.inverse.live_edit().unwrap())));
                assert!(!queue.has_pending());
                for action in [change, fader] {
                    let undo = doc.replay(&action.inverse).unwrap();
                    player.reconcile(Some((&doc, undo.inverse.live_edit().unwrap())));
                    let (_, routes, _) = player.take_written();
                    assert_eq!(routes, 0);
                }
                let undo = doc.replay(&extra.inverse).unwrap();
                player.reconcile(Some((&doc, undo.inverse.live_edit().unwrap())));
            }
            assert!(player.take_single_route());
            let change = edit(&mut doc, amount(0.5));
            player.reconcile(Some((&doc, change.inverse.live_edit().unwrap())));
            assert!(player.take_single_route());
            assert!(player.clips_active() && !player.failed);
        }
    }
}

fn change(doc: &mut ProjectDocument, edit: MixerEdit) -> blue_data::project::ProjectChange {
    doc.submit(ProjectOperation::Mixer(doc.mixer_patch(edit)))
        .unwrap()
        .unwrap()
}

#[test]
fn restoring_the_startup_layout_between_publish_and_adoption_offers_the_saved_amount_once() {
    for reject in [false, true] {
        let mut doc = reopen(MixerTap::Post);
        let (score, plan) = doc.prepare_clips(false, Default::default()).unwrap();
        let state = plan.live_state(&doc).unwrap();
        let route = shared_routing(&doc, &score, &plan).unwrap().unwrap();
        let (mut player, ready, _performer) = starting(&doc);
        let queue = crate::engine::live::Queue::default();
        let handle = player.server.as_ref().unwrap().launcher.as_ref().unwrap();
        let hand_over = HandOver {
            ready,
            unheard: handle.unheard.clone(),
        };
        let [source, room, master] = doc.mixer_snapshot().channels.try_into().unwrap();
        let amount = |amount| MixerEdit::SetSendAmount {
            target: source.post[0].id.clone(),
            amount,
        };
        change(&mut doc, amount(0.625));
        let extra = change(&mut doc, MixerEdit::AddSubchannel {});
        player.advance_live_input_revision(&doc, StartupEdit::Layout);
        hand_over
            .publish(Arc::new(plan), state, queue.clone(), Some(route))
            .unwrap();
        assert!(!queue.has_pending());
        doc.replay(&extra.inverse).unwrap();
        player.advance_live_input_revision(&doc, StartupEdit::Controls);
        player.adopt_live_input();
        assert!(queue.take_notice().is_none());
        let mut delivery = crate::engine::live::Delivery::default();
        let drain = |player: &Player, delivery: &mut crate::engine::live::Delivery, reject| {
            player
                .live
                .as_ref()
                .unwrap()
                .drain_saved(delivery, false, reject)
        };
        // A compiled fader may already be queued when the Send fails.
        let edit = change(
            &mut doc,
            MixerEdit::SetChannelLevel {
                target: room.id,
                level: -12.,
            },
        );
        player.reconcile(Some((&doc, edit.inverse.live_edit().unwrap())));
        assert_eq!(
            drain(&player, &mut delivery, reject),
            ["gate 1 send 0.625", "level -12"]
        );
        let edit = change(
            &mut doc,
            MixerEdit::SetChannelLevel {
                target: master.id,
                level: -9.,
            },
        );
        player.reconcile(Some((&doc, edit.inverse.live_edit().unwrap())));
        assert_eq!(drain(&player, &mut delivery, false), ["level -9"]);
        if reject {
            // Even a fresh topology request cannot carry the failed amount.
            let extra = change(&mut doc, MixerEdit::AddSubchannel {});
            player.reconcile(Some((&doc, extra.inverse.live_edit().unwrap())));
            assert!(drain(&player, &mut delivery, false).is_empty());
            let undo = doc.replay(&extra.inverse).unwrap();
            player.reconcile(Some((&doc, undo.inverse.live_edit().unwrap())));
            assert!(drain(&player, &mut delivery, false).is_empty());
            let restore = change(&mut doc, amount(0.375));
            player.reconcile(Some((&doc, restore.inverse.live_edit().unwrap())));
            assert_eq!(drain(&player, &mut delivery, false), ["gate 1 send 0.375"]);
            let corrected = change(&mut doc, amount(0.5));
            player.reconcile(Some((&doc, corrected.inverse.live_edit().unwrap())));
            assert_eq!(drain(&player, &mut delivery, false), ["gate 1 send 0.5"]);
        }
    }
}

#[test]
fn pending_mute_precedes_attenuation_and_the_saved_send_opening_waits_for_it() {
    for reject in [false, true] {
        let mut doc = reopen(MixerTap::Post);
        let (score, plan) = doc.prepare_clips(false, Default::default()).unwrap();
        let state = plan.live_state(&doc).unwrap();
        let route = shared_routing(&doc, &score, &plan).unwrap().unwrap();
        let (mut player, ready, _performer) = starting(&doc);
        let queue = crate::engine::live::Queue::default();
        let handle = player.server.as_ref().unwrap().launcher.as_ref().unwrap();
        let hand_over = HandOver {
            ready,
            unheard: handle.unheard.clone(),
        };
        let [source, _, master] = doc.mixer_snapshot().channels.try_into().unwrap();
        let mute = change(
            &mut doc,
            MixerEdit::SetChannelGates {
                target: source.id,
                muted: Some(true),
                solo: None,
            },
        );
        player.advance_live_input_revision(&doc, StartupEdit::Controls);
        hand_over
            .publish(Arc::new(plan), state, queue, Some(route))
            .unwrap();
        doc.replay(&mute.inverse).unwrap();
        change(
            &mut doc,
            MixerEdit::SetSendAmount {
                target: source.post[0].id.clone(),
                amount: 0.625,
            },
        );
        change(
            &mut doc,
            MixerEdit::SetChannelLevel {
                target: master.id,
                level: -18.,
            },
        );
        player.advance_live_input_revision(&doc, StartupEdit::Controls);
        player.adopt_live_input();
        let events =
            player
                .live
                .as_ref()
                .unwrap()
                .drain_saved(&mut Default::default(), reject, false);
        assert_eq!(&events[..2], ["gate 0 send 0.375", "level -18"]);
        if reject {
            assert!(
                !events
                    .iter()
                    .any(|event| event.starts_with("gate 1") || event.ends_with("0.625")),
                "{events:?}"
            );
        } else {
            assert_eq!(events[2..], ["gate 1 send 0.625"]);
        }
    }
}

#[test]
fn delayed_saved_send_disable_waits_for_restoration_without_leaking_through_the_master() {
    let mut doc = reopen(MixerTap::Post);
    let (score, plan) = doc.prepare_clips(false, Default::default()).unwrap();
    let state = plan.live_state(&doc).unwrap();
    let route = shared_routing(&doc, &score, &plan).unwrap().unwrap();
    let (mut player, ready, _performer) = starting(&doc);
    let queue = crate::engine::live::Queue::default();
    let handle = player.server.as_ref().unwrap().launcher.as_ref().unwrap();
    let hand_over = HandOver {
        ready,
        unheard: handle.unheard.clone(),
    };
    let [source, _, master] = doc.mixer_snapshot().channels.try_into().unwrap();
    change(
        &mut doc,
        MixerEdit::SetEntryEnabled {
            target: source.post[0].id.clone(),
            enabled: false,
        },
    );
    player.advance_live_input_revision(&doc, StartupEdit::Controls);
    hand_over
        .publish(Arc::new(plan), state, queue.clone(), Some(route))
        .unwrap();
    player.adopt_live_input();
    assert!(!queue.has_pending());
    assert!(queue.take_notice().is_some());
    let edit = change(
        &mut doc,
        MixerEdit::SetChannelLevel {
            target: master.id,
            level: -9.,
        },
    );
    player.reconcile(Some((&doc, edit.inverse.live_edit().unwrap())));
    assert_eq!(
        player
            .live
            .as_ref()
            .unwrap()
            .drain_saved(&mut Default::default(), false, false),
        ["level -9"]
    );
}

#[test]
fn removed_saved_subchannel_keeps_its_compiled_fader_and_switch_across_handover() {
    for (after_adoption, reject, other) in [
        (false, false, false),
        (false, true, false),
        (false, false, true),
        (true, false, false),
        (true, true, false),
    ] {
        let mut doc = reopen(MixerTap::Post);
        let (score, plan) = doc.prepare_clips(false, Default::default()).unwrap();
        let state = plan.live_state(&doc).unwrap();
        let route = shared_routing(&doc, &score, &plan).unwrap().unwrap();
        let (mut player, ready, _performer) = starting(&doc);
        let queue = crate::engine::live::Queue::default();
        let handle = player.server.as_ref().unwrap().launcher.as_ref().unwrap();
        let hand_over = HandOver {
            ready,
            unheard: handle.unheard.clone(),
        };
        let room = doc.mixer_snapshot().channels[1].id.clone();
        let level = |level| MixerEdit::SetChannelLevel {
            target: room.clone(),
            level,
        };
        if !after_adoption || reject {
            change(&mut doc, level(-18.));
            change(
                &mut doc,
                MixerEdit::SetChannelGates {
                    target: room.clone(),
                    muted: Some(true),
                    solo: None,
                },
            );
        }
        if other {
            player.advance_live_input_revision(&doc, StartupEdit::Other);
        }
        let removed = change(
            &mut doc,
            MixerEdit::RemoveSubchannel {
                target: room.clone(),
            },
        );
        player.advance_live_input_revision(&doc, StartupEdit::Layout);
        hand_over
            .publish(Arc::new(plan), state, queue.clone(), Some(route))
            .unwrap();
        assert!(!queue.has_pending());
        let mut delivery = crate::engine::live::Delivery::default();
        if after_adoption {
            player.adopt_live_input();
            let undo = doc.replay(&removed.inverse).unwrap();
            player.reconcile(Some((&doc, undo.inverse.live_edit().unwrap())));
            let writes = player
                .live
                .as_ref()
                .unwrap()
                .drain_saved(&mut delivery, reject, false);
            if reject {
                assert_eq!(
                    writes,
                    ["Subchannel muted", "gate 1 send 0.375", "level -18"]
                );
            }
            let edit = change(&mut doc, level(-24.));
            player.reconcile(Some((&doc, edit.inverse.live_edit().unwrap())));
            assert_eq!(
                player
                    .live
                    .as_ref()
                    .unwrap()
                    .drain_saved(&mut delivery, false, false),
                ["level -24"]
            );
        } else {
            doc.replay(&removed.inverse).unwrap();
            player.advance_live_input_revision(&doc, StartupEdit::Controls);
            player.adopt_live_input();
            assert_eq!(queue.take_notice().is_some(), other);
            let events = player
                .live
                .as_ref()
                .unwrap()
                .drain_saved(&mut delivery, reject, false);
            assert_eq!(
                events,
                ["Subchannel muted", "gate 1 send 0.375", "level -18"]
            );
            if reject {
                let unmute = change(
                    &mut doc,
                    MixerEdit::SetChannelGates {
                        target: room.clone(),
                        muted: Some(false),
                        solo: None,
                    },
                );
                player.reconcile(Some((&doc, unmute.inverse.live_edit().unwrap())));
                let events = player
                    .live
                    .as_ref()
                    .unwrap()
                    .drain_saved(&mut delivery, true, false);
                assert!(
                    !events.iter().any(|e| e.starts_with("gate 1")),
                    "{events:?}"
                );
            }
        }
    }
}

#[test]
fn master_edits_while_the_saved_subchannel_is_absent_keep_its_compiled_fader_after_undo() {
    let mut doc = reopen(MixerTap::Post);
    let (score, plan) = doc.prepare_clips(false, Default::default()).unwrap();
    let state = plan.live_state(&doc).unwrap();
    let route = shared_routing(&doc, &score, &plan).unwrap().unwrap();
    let (mut player, ready, _performer) = starting(&doc);
    let handle = player.server.as_ref().unwrap().launcher.as_ref().unwrap();
    HandOver {
        ready,
        unheard: handle.unheard.clone(),
    }
    .publish(Arc::new(plan), state, Default::default(), Some(route))
    .unwrap();
    player.adopt_live_input();
    let mut delivery = crate::engine::live::Delivery::default();
    let mut apply = |doc: &ProjectDocument, edit: blue_data::project::ProjectChange| {
        player.reconcile(Some((doc, edit.inverse.live_edit().unwrap())));
        let writes = player
            .live
            .as_ref()
            .unwrap()
            .drain_saved(&mut delivery, false, false);
        (edit, writes)
    };
    let [_, room, master] = doc.mixer_snapshot().channels.try_into().unwrap();
    let removed = change(
        &mut doc,
        MixerEdit::RemoveSubchannel {
            target: room.id.clone(),
        },
    );
    let (removed, writes) = apply(&doc, removed);
    assert_eq!(writes, ["gate 1 send 0.375 to Master"]);
    let master_edit = change(
        &mut doc,
        MixerEdit::SetChannelLevel {
            target: master.id,
            level: -9.,
        },
    );
    let (master_edit, writes) = apply(&doc, master_edit);
    assert_eq!(writes, ["level -9"]);
    let undo = doc.replay(&master_edit.inverse).unwrap();
    let (_, writes) = apply(&doc, undo);
    assert_eq!(writes, [format!("level {}", master.level)]);
    let undo = doc.replay(&removed.inverse).unwrap();
    let (_, writes) = apply(&doc, undo);
    assert_eq!(writes, ["gate 1 send 0.375"]);
    let edit = change(
        &mut doc,
        MixerEdit::SetChannelLevel {
            target: room.id,
            level: -24.,
        },
    );
    let (_, writes) = apply(&doc, edit);
    assert_eq!(writes, ["level -24"]);
}

#[test]
fn grouped_restoration_closes_the_saved_subchannel_before_the_master_boost() {
    let mut doc = reopen(MixerTap::Post);
    let (score, plan) = doc.prepare_clips(false, Default::default()).unwrap();
    let state = plan.live_state(&doc).unwrap();
    let route = shared_routing(&doc, &score, &plan).unwrap().unwrap();
    let (mut player, ready, _performer) = starting(&doc);
    let queue = crate::engine::live::Queue::default();
    let handle = player.server.as_ref().unwrap().launcher.as_ref().unwrap();
    let hand_over = HandOver {
        ready,
        unheard: handle.unheard.clone(),
    };
    let [_, room, master] = doc.mixer_snapshot().channels.try_into().unwrap();
    change(
        &mut doc,
        MixerEdit::SetChannelGates {
            target: room.id.clone(),
            muted: Some(true),
            solo: None,
        },
    );
    let removed = change(&mut doc, MixerEdit::RemoveSubchannel { target: room.id });
    let lowered = change(
        &mut doc,
        MixerEdit::SetChannelLevel {
            target: master.id,
            level: -18.,
        },
    );
    // ProjectHistory groups MixerStructure and Manual into a single revision notice.
    let grouped = blue_data::project::LiveEdit::Mixed {
        structural: true,
        routes: true,
        effects: false,
    };
    player.reconcile(Some((&doc, grouped)));
    hand_over
        .publish(Arc::new(plan), state, queue.clone(), Some(route))
        .unwrap();
    player.adopt_live_input();
    let mut delivery = crate::engine::live::Delivery::default();
    assert_eq!(
        player
            .live
            .as_ref()
            .unwrap()
            .drain_saved(&mut delivery, false, false),
        ["level -18"]
    );
    queue.take_notice();
    doc.replay(&lowered.inverse).unwrap();
    doc.replay(&removed.inverse).unwrap();
    assert!(player.reconcile(Some((&doc, grouped))).is_some());
    assert_eq!(
        player
            .live
            .as_ref()
            .unwrap()
            .drain_saved(&mut delivery, false, false),
        [
            "Subchannel muted".to_owned(),
            "gate 1 send 0.375".to_owned(),
            format!("level {}", master.level)
        ]
    );
    assert!(queue.take_notice().is_some());
}

#[test]
fn immediate_restore_waits_for_attenuation_after_a_pending_subchannel_mute() {
    for reject in [false, true] {
        let mut doc = reopen(MixerTap::Post);
        let (score, plan) = doc.prepare_clips(false, Default::default()).unwrap();
        let state = plan.live_state(&doc).unwrap();
        let route = shared_routing(&doc, &score, &plan).unwrap().unwrap();
        let (mut player, ready, _performer) = starting(&doc);
        let handle = player.server.as_ref().unwrap().launcher.as_ref().unwrap();
        let hand_over = HandOver {
            ready,
            unheard: handle.unheard.clone(),
        };
        let room = doc.mixer_snapshot().channels[1].id.clone();
        let mute = change(
            &mut doc,
            MixerEdit::SetChannelGates {
                target: room.clone(),
                muted: Some(true),
                solo: None,
            },
        );
        player.advance_live_input_revision(&doc, StartupEdit::Controls);
        hand_over
            .publish(Arc::new(plan), state, Default::default(), Some(route))
            .unwrap();
        doc.replay(&mute.inverse).unwrap();
        change(
            &mut doc,
            MixerEdit::SetChannelLevel {
                target: room.clone(),
                level: -18.,
            },
        );
        let removed = change(&mut doc, MixerEdit::RemoveSubchannel { target: room });
        player.advance_live_input_revision(&doc, StartupEdit::Layout);
        player.adopt_live_input();
        let undo = doc.replay(&removed.inverse).unwrap();
        player.reconcile(Some((&doc, undo.inverse.live_edit().unwrap())));
        let events =
            player
                .live
                .as_ref()
                .unwrap()
                .drain_saved(&mut Default::default(), reject, false);
        assert_eq!(
            &events[..3],
            ["Subchannel muted", "gate 1 send 0.375", "level -18"]
        );
        if reject {
            assert_eq!(events.len(), 3);
        } else {
            assert_eq!(events[3..], ["gate 1 send 0.375"]);
        }
    }
}

#[test]
fn restored_saved_amount_settles_only_the_compiled_layout_wait() {
    for (restore_before_publish, other, fallback) in [
        (true, false, false),
        (false, false, false),
        (false, true, false),
        (true, false, true),
    ] {
        let mut doc = reopen(MixerTap::Post);
        let (score, plan) = doc.prepare_clips(false, Default::default()).unwrap();
        let state = plan.live_state(&doc).unwrap();
        let route = shared_routing(&doc, &score, &plan).unwrap().unwrap();
        let (mut player, ready, _performer) = starting(&doc);
        player.compiled = Some(Compiled::stand_in(doc.document_id(), &doc.history_state()));
        if other {
            player.mark_waiting();
        }
        let handle = player.server.as_ref().unwrap().launcher.as_ref().unwrap();
        let hand_over = HandOver {
            ready,
            unheard: handle.unheard.clone(),
        };
        let send = doc.mixer_snapshot().channels[0].post[0].id.clone();
        let amount = change(
            &mut doc,
            MixerEdit::SetSendAmount {
                target: send,
                amount: 0.625,
            },
        );
        player.reconcile(Some((&doc, amount.inverse.live_edit().unwrap())));
        let extra = change(&mut doc, MixerEdit::AddSubchannel {});
        player.reconcile(Some((&doc, extra.inverse.live_edit().unwrap())));
        assert!(player.compiled_waits());
        let restore = |doc: &mut ProjectDocument, player: &mut Player| {
            let undo = doc.replay(&extra.inverse).unwrap();
            player.reconcile(Some((doc, undo.inverse.live_edit().unwrap())));
        };
        if restore_before_publish {
            restore(&mut doc, &mut player);
        }
        hand_over
            .publish(
                Arc::new(plan),
                state,
                Default::default(),
                (!fallback).then_some(route),
            )
            .unwrap();
        player.adopt_live_input();
        if !restore_before_publish {
            assert!(player.compiled_waits());
            restore(&mut doc, &mut player);
        }
        if !fallback {
            assert_eq!(
                player
                    .live
                    .as_ref()
                    .unwrap()
                    .drain_saved(&mut Default::default(), false, false),
                ["gate 1 send 0.625"]
            );
        }
        assert_eq!(player.compiled_waits(), other || fallback);
        assert_eq!(player.out_of_date(None), other || fallback);
    }
}

fn automated_project() -> ProjectDocument {
    use blue_data::project::AutomationEdit;
    let xml = reopen(MixerTap::Post)
        .project()
        .unwrap()
        .checked_save_xml()
        .unwrap()
        .replace(
            "</trackLayerGroup>",
            r#"</trackLayerGroup>
          <soundObject type="blue.soundObject.PolyObject">
          <startTime>0</startTime><subjectiveDuration>4</subjectiveDuration>
          <timeBehavior>2</timeBehavior><soundLayer name="Automation"/></soundObject>"#,
        );
    let mut doc = ProjectDocument::default();
    assert!(doc.load_xml(&xml, "automation.blue", "saved").ok);
    let entry = &doc.mixer_snapshot().channels[0].post[0];
    let layer = doc
        .automation_snapshot()
        .layers
        .into_iter()
        .find(|l| !l.track)
        .unwrap();
    let patch = doc.automation_patch(
        layer.id,
        AutomationEdit::Assign {
            owner: entry.id.clone(),
            id: entry.send.as_ref().unwrap().parameter_id.clone(),
            enable: true,
        },
    );
    doc.submit(ProjectOperation::Automation(patch))
        .unwrap()
        .unwrap();
    doc
}

#[test]
fn saved_send_startup_refuses_missing_receipt_and_late_project_change() {
    let mut doc = automated_project();
    let prepared = doc
        .prepare_automated_launcher(false, Default::default())
        .unwrap();
    let queue = crate::engine::live::Queue::default();
    let mut delivery = crate::engine::live::Delivery::default();
    assert!(
        delivery
            .accept_startup_curve(&queue, &doc, &prepared)
            .is_err()
    );
    let patch = doc.mixer_patch(MixerEdit::AddSubchannel {});
    doc.submit(ProjectOperation::Mixer(patch)).unwrap().unwrap();
    assert!(!prepared.matches(&doc));
    let hand_over = HandOver {
        ready: Arc::default(),
        unheard: Arc::new(Mutex::new(Some((Box::new(doc), StartupEdit::Layout)))),
    };
    let result = hand_over.publish(
        prepared.plan().clone(),
        prepared.state().as_ref().clone(),
        queue,
        Some((prepared.routing().clone(), prepared.state().clone())),
    );
    assert!(result.unwrap_err().contains("project changed"));
    assert!(hand_over.ready.lock().unwrap().is_none());
}

#[test]
fn saved_send_release_between_publication_and_adoption_uses_the_confirmed_curve() {
    let mut doc = automated_project();
    let prepared = doc
        .prepare_automated_launcher(false, Default::default())
        .unwrap();
    let (mut player, ready, _performer) = starting(&doc);
    let queue = crate::engine::live::Queue::default();
    let mut delivery = crate::engine::live::Delivery::default();
    delivery
        .simulate_saved_curve(&queue, &doc, &prepared, vec![prepared.target().clone()])
        .unwrap();
    let handle = player.server.as_ref().unwrap().launcher.as_ref().unwrap();
    HandOver {
        ready,
        unheard: handle.unheard.clone(),
    }
    .publish(
        prepared.plan().clone(),
        prepared.state().as_ref().clone(),
        queue.clone(),
        Some((prepared.routing().clone(), prepared.state().clone())),
    )
    .unwrap();
    let layer = doc
        .automation_snapshot()
        .layers
        .into_iter()
        .find(|l| !l.track)
        .unwrap();
    let patch = doc.automation_patch(
        layer.id,
        blue_data::project::AutomationEdit::Remove {
            owner: prepared.target().owner.clone(),
            id: prepared.target().parameter_id.clone(),
        },
    );
    doc.submit(ProjectOperation::Automation(patch))
        .unwrap()
        .unwrap();
    player.advance_live_input_revision(&doc, StartupEdit::Automation);
    player.adopt_live_input();
    delivery.expect_saved_release(&queue, &prepared);
    assert!(queue.take_notice().is_none());
}

#[test]
fn paired_saved_curve_admission_requires_all_receipts_in_order() {
    let mut doc = automated_project();
    crate::test_support::add_automated_pre_send(&mut doc);
    check_paired_receipts(&doc);
    let entry = &doc.mixer_snapshot().channels[0].pre[0];
    let layer = doc
        .automation_snapshot()
        .layers
        .into_iter()
        .find(|l| !l.track)
        .unwrap();
    let patch = doc.automation_patch(
        layer.id,
        blue_data::project::AutomationEdit::Remove {
            owner: entry.id.clone(),
            id: entry.send.as_ref().unwrap().parameter_id.clone(),
        },
    );
    doc.submit(ProjectOperation::Automation(patch))
        .unwrap()
        .unwrap();
    check_paired_receipts(&doc);
}

fn check_paired_receipts(doc: &ProjectDocument) {
    let prepared = doc
        .prepare_automated_launcher(false, Default::default())
        .unwrap();
    let [pre, post] = prepared.targets() else {
        panic!("expected two saved sends")
    };
    let queue = crate::engine::live::Queue::default();
    let mut delivery = crate::engine::live::Delivery::default();
    for targets in [
        vec![pre.clone()],
        vec![post.clone()],
        vec![post.clone(), pre.clone()],
        vec![pre.clone(), pre.clone()],
        vec![pre.clone(), post.clone(), pre.clone()],
    ] {
        assert!(
            delivery
                .simulate_saved_curve(&queue, doc, &prepared, targets)
                .is_err()
        );
    }
    let both = vec![pre.clone(), post.clone()];
    let missing = ProjectDocument::default();
    assert!(
        delivery
            .simulate_saved_curve(&queue, &missing, &prepared, both.clone())
            .is_err()
    );
    // A partial install above would prevent the exact receipt from succeeding.
    delivery
        .simulate_saved_curve(&queue, doc, &prepared, both)
        .unwrap();
    assert!(
        delivery
            .accept_startup_curve(&queue, doc, &prepared)
            .is_err()
    );
}
