//! An observed paste is the only gesture that may introduce this
//! writer. The simulated receipts exercise desktop ordering independently
//! of the host's definition lifetime and measured audio tests.
mod shared;
use super::*;
use blue_data::project::{LiveMixerGainAutomation, ProjectChange};

fn paste(doc: &mut ProjectDocument, tap: MixerTap) -> ProjectChange {
    let strip = usize::from(tap == MixerTap::Post);
    paste_at(doc, strip, tap)
}

fn paste_at(doc: &mut ProjectDocument, strip: usize, tap: MixerTap) -> ProjectChange {
    let study = include_str!("../../../../../../../../rust/fixtures/mixer-insert-study.blue");
    let post = &study
        [study.rfind("<effect>").unwrap()..study.rfind("</effect>").unwrap() + "</effect>".len()];
    let (start, rest) = post.split_once("<opcodeList>").unwrap();
    let (_, end) = rest.split_once("</opcodeList>").unwrap();
    let xml = format!("{start}{end}").replace(
        r#"bdresolution="-1"/>"#,
        r#"bdresolution="-1" automationEnabled="true">
           <line version="2" min="0" max="1">
           <linePoint x="0" y="0.75"/><linePoint x="4" y="0.25"/>
           </line></parameter>"#,
    );
    let op = MixerEdit::PasteEffect {
        channel: doc.mixer_snapshot().channels[strip].id.clone(),
        tap,
        after: None,
        effect: doc.detached_effect_transfer(&xml).unwrap(),
    };
    doc.submit(ProjectOperation::Mixer(doc.mixer_patch(op)))
        .unwrap()
        .unwrap()
}

fn commit(doc: &ProjectDocument, live: &mut Live, change: &ProjectChange) {
    let kind = change.inverse.live_edit().unwrap();
    assert!(
        !live.commit(doc, kind),
        "{kind:?}: {:?}",
        live.queue().take_notice()
    );
}

fn receive(queue: &Queue, automated: bool) -> Option<LiveMixerGainAutomation> {
    queue
        .deliver_routing_with(pop(queue), &Log::default(), |candidate, _| {
            assert_eq!(candidate.inserted_gain_automation().is_some(), automated);
            assert!(candidate.cold_manual_gains().is_empty());
            gain_receipt(candidate.revision(), u64::from(candidate.revision()))
        })
        .unwrap();
    assert_eq!(queue.take_notice(), None);
    let state = queue.lock();
    assert!(state.manual_gains.is_empty());
    state
        .gate_owners
        .as_ref()
        .unwrap()
        .inserted_gain_automation()
        .cloned()
}

#[test]
fn observed_paste_undo_and_redo_bind_the_same_lane_without_a_manual_control() {
    for tap in [MixerTap::Post, MixerTap::Pre] {
        let (mut doc, mut live, startup) = start();
        let queue = live.queue();
        queue.activate_mixer(&startup);
        let change = paste(&mut doc, tap);
        commit(&doc, &mut live, &change);
        let lane = receive(&queue, true).unwrap();
        assert_eq!(lane.site, if tap == MixerTap::Post { 3 } else { 0 });
        let id = lane.binding.parameter_id();
        assert!(
            live.state
                .manual_gain_preview(&lane.owner, id, 0.25)
                .is_none()
        );
        assert!(live.state.manual_preview(&lane.owner, id, 0.25).is_err());
        let undo = doc.replay(&change.inverse).unwrap();
        commit(&doc, &mut live, &undo);
        assert_eq!(receive(&queue, false), None);
        let redo = doc.replay(&undo.inverse).unwrap();
        commit(&doc, &mut live, &redo);
        assert_eq!(receive(&queue, true), Some(lane));
        assert!(queue.lock().pending.is_empty());
    }
}

const NEW_SITES: [(usize, MixerTap, usize, usize); 4] = [
    (0, MixerTap::Post, 1, 1),
    (1, MixerTap::Pre, 2, 1),
    (1, MixerTap::Post, 3, 0),
    (2, MixerTap::Pre, 4, 0),
];

fn paste_confirmed(
    strip: usize,
    tap: MixerTap,
) -> (ProjectDocument, Live, LiveMixerGainAutomation) {
    let fixture = include_str!("../../../../../../../../rust/fixtures/live-terminal-return.blue")
        .replace(
            "<outChannel>Room</outChannel>",
            "<outChannel>Master</outChannel>",
        )
        // A single parallel Subchannel with a Source Post Send alone
        // retains fixed previews. This Pre Send selects ordered routing.
        .replace(
            "<name>Room</name>",
            r#"<name>Room</name><effectsChain bin="pre">
              <send><sendChannel>Master</sendChannel><level>0.5</level><enabled>true</enabled></send>
            </effectsChain>"#,
        );
    let mut doc = ProjectDocument::default();
    assert!(doc.load_xml(&fixture, "room.blue", "room").ok);
    let plan = Arc::new(doc.to_realtime_engine_plan().unwrap());
    let startup = MixerStartup::prepare(&doc, &plan).unwrap();
    let MixerStartup::Routing(_, _, state) = &startup else {
        panic!("expected routed Score")
    };
    let mut live = Live::new(plan, state.as_ref().clone());
    let queue = live.queue();
    queue.activate_mixer(&startup);
    let change = paste_at(&mut doc, strip, tap);
    commit(&doc, &mut live, &change);
    let lane = receive(&queue, true).unwrap();
    // receive() simulates only the inner routing acknowledgement.
    queue.lock().dynamic_pending = false;
    (doc, live, lane)
}

#[test]
fn a_confirmed_writer_cannot_follow_a_move_to_another_eligible_tap() {
    for (strip, tap, site, sends) in NEW_SITES {
        let (mut doc, mut live, lane) = paste_confirmed(strip, tap);
        let queue = live.queue();
        assert_eq!((lane.site, lane.before), (site, sends));
        let moved = edit(
            &mut doc,
            MixerEdit::MoveEntry {
                target: lane.owner.clone(),
                tap: if tap == MixerTap::Post {
                    MixerTap::Pre
                } else {
                    MixerTap::Post
                },
                index: 0,
            },
        );
        assert!(live.commit(&doc, moved), "site {site}");
        assert!(queue.take_notice().is_some());
        let state = queue.lock();
        assert!(state.pending.is_empty());
        let owners = state.gate_owners.as_ref().unwrap();
        assert_eq!(owners.inserted_gain_automation(), Some(&lane));
        assert_eq!(
            owners.cold_placements(),
            [(lane.owner.clone(), site, sends)]
        );
    }
}

#[test]
fn older_paste_history_cannot_borrow_the_latest_gain_authority() {
    let (mut doc, mut live, startup) = start();
    let queue = live.queue();
    queue.activate_mixer(&startup);
    let first = paste(&mut doc, MixerTap::Post);
    commit(&doc, &mut live, &first);
    let a = receive(&queue, true).unwrap();
    let abandoned = doc.replay(&first.inverse).unwrap();
    commit(&doc, &mut live, &abandoned);
    assert_eq!(receive(&queue, false), None);
    let second = paste(&mut doc, MixerTap::Post);
    commit(&doc, &mut live, &second);
    let b = receive(&queue, true).unwrap();
    assert_ne!(a.owner, b.owner);
    let undo = doc.replay(&second.inverse).unwrap();
    commit(&doc, &mut live, &undo);
    assert_eq!(receive(&queue, false), None);

    // Returning to the same empty state is not authority to replay a
    // discarded branch. Only the new paste's Redo can restore its owner.
    assert!(matches!(
        doc.replay(&abandoned.inverse),
        Err(blue_data::project::EditError::RedoUnavailable)
    ));
    assert!(queue.lock().pending.is_empty());
    let redo = doc.replay(&undo.inverse).unwrap();
    commit(&doc, &mut live, &redo);
    assert_eq!(receive(&queue, true), Some(b));
}

#[test]
fn a_switch_can_reopen_only_the_confirmed_gain_even_if_paste_is_still_queued() {
    check_queued_switch(|| {
        let (doc, live, startup) = start();
        live.queue().activate_mixer(&startup);
        (doc, live)
    });
}

fn check_queued_switch(start: impl Fn() -> (ProjectDocument, Live)) {
    for reject in [false, true] {
        let (mut doc, mut live) = start();
        let queue = live.queue();
        let change = paste(&mut doc, MixerTap::Post);
        commit(&doc, &mut live, &change);
        let source = doc.mixer_snapshot().channels[0].id.clone();
        mute(&mut doc, &mut live, &source, true);
        mute(&mut doc, &mut live, &source, false);
        let lane = if reject {
            queue
                .deliver_routing_with(pop(&queue), &Log::default(), |_, _| {
                    Err(DeliveryError::Rejected("definition refused".into()))
                })
                .unwrap();
            assert!(queue.take_notice().unwrap().contains("definition refused"));
            None
        } else {
            receive(&queue, true)
        };
        assert_eq!(receive(&queue, false), lane);
        assert_eq!(
            queue.lock().audible_graph.as_ref().unwrap().strips[0].gate,
            0.
        );
        if reject {
            // The worker must not retry the refused paste. A partial image
            // cannot reopen the confirmed dry mix over a pending insert.
            let old = queue.lock().gate_owners.clone().unwrap();
            queue
                .deliver_routing_with(pop(&queue), &Log::default(), |mut candidate, _| {
                    assert!(candidate.gates_only());
                    assert!(candidate.resolve_dynamic(&old, 256, 1024).is_err());
                    Err(DeliveryError::Rejected("pending insert".into()))
                })
                .unwrap();
            assert!(queue.take_notice().unwrap().contains("pending insert"));
            let state = queue.lock();
            assert!(state.cold_delivery_refusal.is_some());
            assert_eq!(state.audible_graph.as_ref().unwrap().strips[0].gate, 0.);
            assert!(
                state
                    .gate_owners
                    .as_ref()
                    .unwrap()
                    .inserted_gain_automation()
                    .is_none()
            );
        } else {
            assert_eq!(receive(&queue, false), lane);
            assert_eq!(
                queue.lock().audible_graph.as_ref().unwrap().strips[0].gate,
                1.
            );
        }
    }
}

#[test]
fn no_startup_shared_skipped_or_unobserved_replay_can_introduce_a_writer() {
    for scenario in ["startup", "shared", "gap", "replay"] {
        let (mut doc, mut live, startup) = start();
        let queue = live.queue();
        if scenario == "startup" {
            queue.await_mixer();
        } else {
            queue.activate_mixer(&startup);
        }
        if scenario == "shared" {
            live.live_input = true;
            queue.lock().shared_routes = Some(SharedRouteFeedback::default());
        }
        if scenario == "gap" {
            let source = doc.mixer_snapshot().channels[0].id.clone();
            edit(
                &mut doc,
                MixerEdit::SetChannelLevel {
                    target: source,
                    level: -3.,
                },
            );
        }
        let mut change = paste(&mut doc, MixerTap::Post);
        if scenario == "replay" {
            let undo = doc.replay(&change.inverse).unwrap();
            commit(&doc, &mut live, &undo);
            receive(&queue, false);
            change = doc.replay(&undo.inverse).unwrap();
        }
        assert!(
            live.commit(&doc, change.inverse.live_edit().unwrap()),
            "{scenario}"
        );
        assert!(queue.lock().pending.is_empty(), "{scenario}");
    }
}

#[test]
fn a_refused_insert_cannot_return_on_an_unrelated_undo_but_its_own_redo_can_retry() {
    let (mut doc, mut live, startup) = start();
    let queue = live.queue();
    queue.activate_mixer(&startup);
    let change = paste(&mut doc, MixerTap::Post);
    commit(&doc, &mut live, &change);
    queue
        .deliver_routing_with(pop(&queue), &Log::default(), |_, _| {
            Err(DeliveryError::Rejected("definition refused".into()))
        })
        .unwrap();
    assert!(queue.take_notice().unwrap().contains("definition refused"));
    let patch = doc.mixer_patch(MixerEdit::AddSubchannel {});
    let extra = doc.submit(ProjectOperation::Mixer(patch)).unwrap().unwrap();
    assert!(live.commit(&doc, extra.inverse.live_edit().unwrap()));
    assert!(queue.take_notice().unwrap().contains("next Play"));
    let undo = doc.replay(&extra.inverse).unwrap();
    assert!(live.commit(&doc, undo.inverse.live_edit().unwrap()));
    assert!(queue.take_notice().unwrap().contains("next Play"));
    assert!(queue.lock().pending.is_empty());
    let undo = doc.replay(&change.inverse).unwrap();
    commit(&doc, &mut live, &undo);
    assert_eq!(receive(&queue, false), None);
    let redo = doc.replay(&undo.inverse).unwrap();
    commit(&doc, &mut live, &redo);
    assert!(receive(&queue, true).is_some());
}

#[test]
fn incomplete_receipts_or_superseded_pastes_cannot_grant_an_automated_owner() {
    for stale in [true, false] {
        let (mut doc, mut live, startup) = start();
        let queue = live.queue();
        queue.activate_mixer(&startup);
        let change = paste(&mut doc, MixerTap::Post);
        commit(&doc, &mut live, &change);
        let update = pop(&queue);
        if stale {
            update.desired.store(doc.revision() + 1, Ordering::Release);
        }
        let result = queue.deliver_routing_with(update, &Log::default(), |_, _| {
            assert!(!stale);
            Ok(None)
        });
        if stale {
            result.unwrap();
        } else {
            assert!(matches!(result, Err(DeliveryError::Unresolved(_))));
        }
        let state = queue.lock();
        assert!(
            state
                .gate_owners
                .as_ref()
                .unwrap()
                .cold_placements()
                .is_empty()
        );
        assert!(state.manual_gains.is_empty());
    }
}

#[test]
fn an_independent_fader_neither_republishes_nor_retargets_the_confirmed_writer() {
    for tap in [MixerTap::Post, MixerTap::Pre] {
        let (mut doc, mut live, startup) = start();
        let queue = live.queue();
        queue.activate_mixer(&startup);
        let change = paste(&mut doc, tap);
        commit(&doc, &mut live, &change);
        let lane = receive(&queue, true).unwrap();
        let target = doc.mixer_snapshot().channels[0].id.clone();
        let kind = edit(
            &mut doc,
            MixerEdit::SetChannelLevel {
                target: target.clone(),
                level: -3.,
            },
        );
        assert!(!live.commit(&doc, kind));
        let mut state = queue.lock();
        let Some(Pending::Controls(batch)) = state.pending.pop_front() else {
            panic!("expected a compiled fader write");
        };
        assert_eq!(batch.values.len(), 1);
        assert_eq!(batch.values[0].owner, target);
        assert!(state.pending.is_empty());
        assert_eq!(
            state
                .gate_owners
                .as_ref()
                .unwrap()
                .inserted_gain_automation(),
            Some(&lane)
        );
    }
}

#[test]
fn a_compiled_fader_change_does_not_prevent_an_exact_switch_restoration() {
    let (mut doc, mut live, startup) = start();
    let queue = live.queue();
    queue.activate_mixer(&startup);
    let change = paste(&mut doc, MixerTap::Post);
    commit(&doc, &mut live, &change);
    let lane = receive(&queue, true).unwrap();
    let source = doc.mixer_snapshot().channels[0].id.clone();
    let kind = edit(
        &mut doc,
        MixerEdit::SetChannelLevel {
            target: source.clone(),
            level: -3.,
        },
    );
    assert!(!live.commit(&doc, kind));
    assert!(matches!(
        queue.lock().pending.pop_front(),
        Some(Pending::Controls(_))
    ));
    for muted in [true, false] {
        mute(&mut doc, &mut live, &source, muted);
        let update = pop(&queue);
        let proof = update.decision.as_ref().unwrap();
        assert!(proof.gates_only() && proof.proves_inserted_gain_gate());
        assert!(proof.inserted_gain_automation().is_none());
        let owners = queue.lock().gate_owners.clone().unwrap();
        queue
            .deliver_routing_with(update, &Log::default(), |mut candidate, _| {
                let next = candidate.resolve_dynamic(&owners, 256, 1024).unwrap();
                assert_eq!(next.inserted_gain_automation(), Some(&lane));
                assert_eq!(
                    candidate.graph().strips[0].gate,
                    if muted { 0. } else { 1. }
                );
                gain_receipt(candidate.revision(), u64::from(candidate.revision()))
            })
            .unwrap();
        assert_eq!(queue.take_notice(), None);
    }
}

#[test]
fn undoing_an_incompatible_edit_restores_the_confirmed_gain_then_undo_can_retire_it() {
    for (bypass, reopen) in [(true, false), (false, false), (true, true), (false, true)] {
        let (mut doc, mut live, startup) = start();
        let queue = live.queue();
        queue.activate_mixer(&startup);
        let change = paste(&mut doc, MixerTap::Post);
        commit(&doc, &mut live, &change);
        let lane = receive(&queue, true).unwrap();
        let edit = if bypass {
            MixerEdit::SetEntryEnabled {
                target: lane.owner.clone(),
                enabled: false,
            }
        } else {
            MixerEdit::AddSubchannel {}
        };
        let extra = doc
            .submit(ProjectOperation::Mixer(doc.mixer_patch(edit)))
            .unwrap()
            .unwrap();
        assert!(live.commit(&doc, extra.inverse.live_edit().unwrap()));
        assert!(queue.take_notice().is_some());
        assert!(queue.lock().blocked_cold_inserts.is_some());
        let restore = doc.replay(&extra.inverse).unwrap();
        commit(&doc, &mut live, &restore);
        let update = pop(&queue);
        assert!(!update.gain_paste);
        if reopen {
            // Both switch requests observe the refusal while the exact
            // restoration in front of them is still waiting on the worker.
            let source = doc.mixer_snapshot().channels[0].id.clone();
            mute(&mut doc, &mut live, &source, true);
            mute(&mut doc, &mut live, &source, false);
        }
        queue
            .deliver_routing_with(update, &Log::default(), |candidate, _| {
                assert_eq!(candidate.inserted_gain_automation(), Some(&lane));
                Ok(None)
            })
            .unwrap();
        assert!(queue.lock().blocked_cold_inserts.is_none());
        if reopen {
            for expected in [0., 1.] {
                assert_eq!(receive(&queue, false).as_ref(), Some(&lane));
                assert_eq!(
                    queue.lock().audible_graph.as_ref().unwrap().strips[0].gate,
                    expected
                );
            }
            continue;
        }
        let undo = doc.replay(&change.inverse).unwrap();
        commit(&doc, &mut live, &undo);
        assert_eq!(receive(&queue, false), None);
    }
}

#[test]
fn restoring_an_installed_gain_preserves_a_prior_mute_or_independent_fader() {
    for tap in [MixerTap::Pre, MixerTap::Post] {
        for bypass in [false, true] {
            for muted in [true, false] {
                let (mut doc, mut live, startup) = start();
                let queue = live.queue();
                queue.activate_mixer(&startup);
                let change = paste(&mut doc, tap);
                commit(&doc, &mut live, &change);
                let lane = receive(&queue, true).unwrap();
                let source = doc.mixer_snapshot().channels[0].id.clone();
                let control = if muted {
                    MixerEdit::SetChannelGates {
                        target: source.clone(),
                        muted: Some(true),
                        solo: None,
                    }
                } else {
                    MixerEdit::SetChannelLevel {
                        target: source.clone(),
                        level: -3.,
                    }
                };
                let patch = doc.mixer_patch(control);
                let independent = doc.submit(ProjectOperation::Mixer(patch)).unwrap().unwrap();
                commit(&doc, &mut live, &independent);
                if muted {
                    assert_eq!(receive(&queue, false).as_ref(), Some(&lane));
                } else {
                    assert!(matches!(
                        queue.lock().pending.pop_front(),
                        Some(Pending::Controls(_))
                    ));
                }
                let edit = if bypass {
                    MixerEdit::SetEntryEnabled {
                        target: lane.owner.clone(),
                        enabled: false,
                    }
                } else {
                    MixerEdit::AddSubchannel {}
                };
                let patch = doc.mixer_patch(edit);
                let extra = doc.submit(ProjectOperation::Mixer(patch)).unwrap().unwrap();
                assert!(live.commit(&doc, extra.inverse.live_edit().unwrap()));
                assert!(queue.take_notice().is_some());
                assert!(queue.lock().blocked_cold_inserts.is_some());
                let restore = doc.replay(&extra.inverse).unwrap();
                commit(&doc, &mut live, &restore);
                let update = pop(&queue);
                assert!(!update.gain_paste);
                if muted {
                    mute(&mut doc, &mut live, &source, false);
                }
                queue
                    .deliver_routing_with(update, &Log::default(), |_, _| {
                        panic!("an exact receipt check must not publish a startup graph")
                    })
                    .unwrap();
                assert!(queue.lock().blocked_cold_inserts.is_none());
                if muted {
                    assert_eq!(
                        queue.lock().audible_graph.as_ref().unwrap().strips[0].gate,
                        0.
                    );
                    assert_eq!(receive(&queue, false).as_ref(), Some(&lane));
                    assert_eq!(
                        queue.lock().audible_graph.as_ref().unwrap().strips[0].gate,
                        1.
                    );
                } else {
                    let undo = doc.replay(&independent.inverse).unwrap();
                    commit(&doc, &mut live, &undo);
                    assert!(matches!(
                        queue.lock().pending.pop_front(),
                        Some(Pending::Controls(_))
                    ));
                    let undo = doc.replay(&change.inverse).unwrap();
                    commit(&doc, &mut live, &undo);
                    assert_eq!(receive(&queue, false), None);
                }
            }
        }
    }
}

#[test]
fn restoring_behind_a_pending_paste_only_consults_the_result_of_that_paste() {
    check_pending_restore(|| {
        let (doc, live, startup) = start();
        live.queue().activate_mixer(&startup);
        (doc, live)
    });
}

fn check_pending_restore(start: impl Fn() -> (ProjectDocument, Live)) {
    for reject in [false, true] {
        let (mut doc, mut live) = start();
        let queue = live.queue();
        let change = paste(&mut doc, MixerTap::Post);
        commit(&doc, &mut live, &change);
        let patch = doc.mixer_patch(MixerEdit::AddSubchannel {});
        let extra = doc.submit(ProjectOperation::Mixer(patch)).unwrap().unwrap();
        assert!(live.commit(&doc, extra.inverse.live_edit().unwrap()));
        assert!(queue.take_notice().is_some());
        let restore = doc.replay(&extra.inverse).unwrap();
        commit(&doc, &mut live, &restore);
        let insert = pop(&queue);
        let confirmation = pop(&queue);
        assert!(insert.gain_paste && !confirmation.gain_paste);
        queue
            .deliver_routing_with(insert, &Log::default(), |candidate, _| {
                assert!(candidate.inserted_gain_automation().is_some());
                if reject {
                    Err(DeliveryError::Rejected("definition refused".into()))
                } else {
                    gain_receipt(candidate.revision(), u64::from(candidate.revision()))
                }
            })
            .unwrap();
        if reject {
            assert!(queue.take_notice().unwrap().contains("definition refused"));
        }
        assert!(queue.lock().blocked_cold_inserts.is_some());
        queue
            .deliver_routing_with(confirmation, &Log::default(), |_, _| {
                panic!("a receipt check must never install or retry an insert")
            })
            .unwrap();
        assert_eq!(queue.lock().blocked_cold_inserts.is_some(), reject);
        if reject {
            assert!(queue.take_notice().unwrap().contains("not confirmed"));
            assert!(
                queue
                    .lock()
                    .gate_owners
                    .as_ref()
                    .unwrap()
                    .inserted_gain_automation()
                    .is_none()
            );
        } else {
            let undo = doc.replay(&change.inverse).unwrap();
            commit(&doc, &mut live, &undo);
            assert_eq!(receive(&queue, false), None);
        }
    }
}

#[test]
fn a_queued_mute_between_paste_and_deferred_edit_does_not_strand_undo() {
    let (mut doc, mut live, startup) = start();
    let queue = live.queue();
    queue.activate_mixer(&startup);
    let change = paste(&mut doc, MixerTap::Post);
    commit(&doc, &mut live, &change);
    let patch = doc.mixer_patch(MixerEdit::SetChannelGates {
        target: doc.mixer_snapshot().channels[0].id.clone(),
        muted: Some(true),
        solo: None,
    });
    let mute = doc.submit(ProjectOperation::Mixer(patch)).unwrap().unwrap();
    commit(&doc, &mut live, &mute);
    let patch = doc.mixer_patch(MixerEdit::AddSubchannel {});
    let extra = doc.submit(ProjectOperation::Mixer(patch)).unwrap().unwrap();
    assert!(live.commit(&doc, extra.inverse.live_edit().unwrap()));
    assert!(queue.take_notice().is_some());
    let restore = doc.replay(&extra.inverse).unwrap();
    commit(&doc, &mut live, &restore);

    let lane = receive(&queue, true).unwrap();
    assert_eq!(receive(&queue, false).as_ref(), Some(&lane));
    queue
        .deliver_routing_with(pop(&queue), &Log::default(), |_, _| {
            panic!("checking the confirmed gain cannot publish another")
        })
        .unwrap();
    assert!(queue.lock().blocked_cold_inserts.is_none());
    assert_eq!(
        queue.lock().audible_graph.as_ref().unwrap().strips[0].gate,
        0.
    );
    let unmute = doc.replay(&mute.inverse).unwrap();
    commit(&doc, &mut live, &unmute);
    assert_eq!(receive(&queue, false).as_ref(), Some(&lane));
    assert_eq!(
        queue.lock().audible_graph.as_ref().unwrap().strips[0].gate,
        1.
    );
    let undo = doc.replay(&change.inverse).unwrap();
    commit(&doc, &mut live, &undo);
    assert_eq!(receive(&queue, false), None);
}

#[test]
fn compiled_render_time_and_undo_leave_a_confirmed_gain_unfenced() {
    for pending in [true, false] {
        let (mut doc, mut live, startup) = start();
        let queue = live.queue();
        queue.activate_mixer(&startup);
        let change = paste(&mut doc, MixerTap::Post);
        commit(&doc, &mut live, &change);
        let lane = (!pending).then(|| receive(&queue, true).unwrap());
        let patch = doc.mixer_patch(MixerEdit::SetExtraRenderTime { beats: 2. });
        let extra = doc.submit(ProjectOperation::Mixer(patch)).unwrap().unwrap();
        let check =
            |doc: &ProjectDocument, live: &mut Live, operation: &ProjectChange, queued: bool| {
                assert_eq!(operation.inverse.live_edit(), Some(LiveEdit::Compiled));
                live.commit(doc, LiveEdit::Compiled);
                queue.take_notice();
                assert!(queue.lock().blocked_cold_inserts.is_none());
                assert_eq!(queue.lock().pending.len(), usize::from(queued));
            };
        check(&doc, &mut live, &extra, pending);
        let lane = lane.unwrap_or_else(|| receive(&queue, true).unwrap());
        let restore = doc.replay(&extra.inverse).unwrap();
        check(&doc, &mut live, &restore, false);
        let source = doc.mixer_snapshot().channels[0].id.clone();
        let patch = doc.mixer_patch(MixerEdit::SetChannelGates {
            target: source,
            muted: Some(true),
            solo: None,
        });
        let mut edit = doc.submit(ProjectOperation::Mixer(patch)).unwrap().unwrap();
        for muted in [true, false] {
            if !muted {
                edit = doc.replay(&edit.inverse).unwrap();
            }
            commit(&doc, &mut live, &edit);
            assert_eq!(receive(&queue, false).as_ref(), Some(&lane));
            assert_eq!(
                queue.lock().audible_graph.as_ref().unwrap().strips[0].gate,
                if muted { 0. } else { 1. }
            );
        }
        let undo = doc.replay(&change.inverse).unwrap();
        commit(&doc, &mut live, &undo);
        assert_eq!(receive(&queue, false), None);
    }
}

mod points;
