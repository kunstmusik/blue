//! Headless queue checks. Actual signal and processor ownership are also
//! exercised separately on a managed engine.
use super::*;
use crate::engine::live::{Delivery, Write};
use blue_data::project::AutomationEdit;

fn prepare_gain() -> (ProjectHistory, Live, MixerStartup, String, String) {
    let xml = include_str!("../../../../../../../../rust/fixtures/automation-gain.blue");
    let (before, after) = xml.rsplit_once(r#"<effectsChain bin="post"/>"#).unwrap();
    let xml = format!(
        r#"{before}<effectsChain bin="post">{}</effectsChain>{after}"#,
        effect_xml("Gain")
    )
    .replace("<mixer>", r#"<mixer panningEnabled="false">"#);
    let mut doc = ProjectDocument::default();
    assert!(doc.load_xml(&xml, "gain.blue", "transfer-gain").ok);
    let plan = Arc::new(doc.to_realtime_engine_plan().unwrap());
    let startup = MixerStartup::prepare(&doc, &plan).unwrap();
    let MixerStartup::Routing(layout, _, state) = &startup else {
        panic!("expected the movable gain profile")
    };
    let [source, master] = doc.mixer_snapshot().channels.try_into().unwrap();
    let owner = master.post[0].id.clone();
    assert_eq!(layout.initial().processors[0].key, owner);
    assert!(layout.initial().processors[0].binding.is_some());
    let live = Live::new(plan, state.as_ref().clone());
    (ProjectHistory::new(doc), live, startup, source.id, owner)
}

fn gain_pass() -> (ProjectHistory, Live, Queue, String, String) {
    let (history, live, startup, source, owner) = prepare_gain();
    let queue = live.queue();
    queue.activate_mixer(&startup);
    assert_eq!(placement(&queue), (3, 0));
    (history, live, queue, source, owner)
}

fn placement(queue: &Queue) -> (usize, usize) {
    queue
        .lock()
        .gate_owners
        .as_ref()
        .unwrap()
        .warm_placement()
        .unwrap()
}

fn accept(queue: &Queue) {
    queue
        .deliver_routing_with(pop(queue), &Log::default(), |candidate, _| {
            gain_receipt(candidate.revision(), u64::from(candidate.revision()))
        })
        .unwrap();
    assert_eq!(queue.take_notice(), None);
}

fn commit(history: &ProjectHistory, live: &mut Live, undo: bool) {
    assert!(!live.commit(history.document(), history.live_change(undo).unwrap()));
}

#[test]
fn moved_gain_history_preserves_the_original_writer_and_control_channel() {
    let (mut history, mut live, queue, source, owner) = gain_pass();
    let plan = live.plan.clone();
    let writer = plan
        .controls
        .iter()
        .find(|p| p.parameter_id == "Gain-gain")
        .unwrap();
    assert_eq!(writer.owner, owner);
    let initial = queue.lock().audible_rack.clone();
    assert!(perform(&mut history, transfer(&owner, &source, 0)));
    for (travel, expected) in [(None, (0, 0)), (Some(false), (3, 0)), (Some(true), (0, 0))] {
        if let Some(redo) = travel {
            history.travel(redo).unwrap().unwrap();
        }
        commit(&history, &mut live, travel == Some(false));
        accept(&queue);
        assert_eq!(placement(&queue), expected);
        assert_eq!(queue.lock().audible_rack, initial);
        assert_eq!(history.dirty(), expected == (0, 0));
    }
    assert!(perform(&mut history, master_gain_edit(&owner, 0.25)));
    commit(&history, &mut live, false);
    let mut delivery = Delivery::default();
    for (travel, expected) in [(None, 0.25), (Some(false), 0.5), (Some(true), 0.25)] {
        if let Some(redo) = travel {
            history.travel(redo).unwrap().unwrap();
            commit(&history, &mut live, !redo);
        }
        assert!(queue.awaiting_bypasses().unwrap().is_empty());
        let mut writes = vec![];
        delivery
            .drain(&plan, &queue, |write| {
                let Write::Controls(values) = write else {
                    panic!("the bound value must not replace the graph")
                };
                writes.extend(values);
                Ok(())
            })
            .unwrap();
        assert_eq!(
            writes,
            [(writer.channel.clone(), expected)],
            "travel {travel:?}"
        );
    }
    assert!(live.bindings_current);
    assert_eq!(placement(&queue), (0, 0));
}

#[test]
fn refused_gain_move_or_enable_cannot_ride_a_queued_subchannel_addition() {
    for enable in [false, true] {
        let (mut history, mut live, queue, source, owner) = gain_pass();
        let moved = || transfer(&owner, &source, 0);
        let switch = |enabled| MixerEdit::SetEntryEnabled {
            target: owner.clone(),
            enabled,
        };
        if enable {
            for edit in [moved(), switch(false)] {
                assert!(perform(&mut history, edit));
                commit(&history, &mut live, false);
                accept(&queue);
            }
        }
        let site = placement(&queue);
        let rack = queue.lock().audible_rack.clone();
        for edit in [
            if enable { switch(true) } else { moved() },
            MixerEdit::AddSubchannel {},
        ] {
            assert!(perform(&mut history, edit));
            commit(&history, &mut live, false);
        }
        queue
            .deliver_routing_with(pop(&queue), &Log::default(), |_, _| {
                Err(DeliveryError::Rejected("refused".into()))
            })
            .unwrap();
        assert!(queue.take_notice().is_some());
        queue
            .deliver_routing_with(pop(&queue), &Log::default(), |_, _| {
                panic!("an unrelated edit retried the refused gain")
            })
            .unwrap();
        assert!(queue.take_notice().unwrap().contains("Restore"));
        assert_eq!(placement(&queue), site);
        assert_eq!(queue.lock().audible_rack, rack);
        // Restore both edits together, then deliberately retry the move or enable.
        history.travel(false).unwrap().unwrap();
        history.travel(false).unwrap().unwrap();
        commit(&history, &mut live, true);
        accept(&queue);
        history.travel(true).unwrap().unwrap();
        commit(&history, &mut live, false);
        accept(&queue);
        assert_eq!(placement(&queue), (0, 0));
        assert!(queue.lock().audible_rack.as_ref().unwrap().processors[0].enabled);
    }
}

#[test]
fn changed_definition_cannot_take_over_a_moved_gain() {
    let (mut history, mut live, queue, source, owner) = gain_pass();
    assert!(perform(&mut history, transfer(&owner, &source, 0)));
    commit(&history, &mut live, false);
    accept(&queue);
    let rack = queue.lock().audible_rack.clone();
    assert!(perform(&mut history, crossed_lanes(owner)));
    live.commit(history.document(), history.live_change(false).unwrap());
    Delivery::default()
        .drain(&live.plan, &queue, |_| {
            panic!("an incompatible edit reached the engine")
        })
        .unwrap();
    assert!(queue.take_notice().is_some());
    assert!(queue.lock().pending.is_empty());
    assert_eq!(placement(&queue), (0, 0));
    assert_eq!(queue.lock().audible_rack, rack);
}

#[test]
fn moved_gain_hands_its_existing_writer_to_automation_and_back() {
    let (mut history, mut live, queue, source, owner) = gain_pass();
    assert!(perform(&mut history, transfer(&owner, &source, 0)));
    commit(&history, &mut live, false);
    accept(&queue);
    let rack = queue.lock().audible_rack.clone();
    let writer = live
        .plan
        .controls
        .iter()
        .find(|c| c.owner == owner)
        .unwrap()
        .channel
        .clone();
    let doc = history.document();
    let layer = doc.automation_snapshot().layers[0].id.clone();
    let patch = doc.automation_patch(
        layer,
        AutomationEdit::Assign {
            owner: owner.clone(),
            id: "Gain-gain".into(),
            enable: true,
        },
    );
    history
        .perform(ProjectOperation::Automation(patch), "Assign", &[], None)
        .unwrap()
        .unwrap();
    let mut worker = Delivery::default();
    for undo in [false, true] {
        if undo {
            history.travel(false).unwrap().unwrap();
        }
        commit(&history, &mut live, undo);
        assert_eq!(
            live.state.preview_values(&owner, "Gain-gain", 0.25).is_ok(),
            undo
        );
        let mut writes = vec![];
        worker
            .drain(&live.plan, &queue, |write| {
                match write {
                    Write::Controls(values) => {
                        assert_eq!(values, [(writer.clone(), 0.5)]);
                        writes.push("write");
                    }
                    Write::Delete(channel) => {
                        assert_eq!(channel, writer);
                        writes.push("delete");
                    }
                    _ => panic!("a one-point handoff must stay on the existing writer"),
                }
                Ok(())
            })
            .unwrap();
        assert_eq!(writes, ["delete", "write"]);
        assert_eq!(worker.lane(&live.plan, &writer).0, !undo);
        assert_eq!(queue.take_notice(), None);
        assert_eq!(placement(&queue), (0, 0));
        assert_eq!(queue.lock().audible_rack, rack);
    }
}

fn crossed_lanes(owner: String) -> MixerEdit {
    MixerEdit::EditEffect {
        target: owner,
        edits: vec![EffectEdit::Definition {
            name: "Gain".into(),
            inputs: 2,
            outputs: 2,
            modern: false,
            code: "aout1 = ain2 * <gain>\naout2 = ain1 * <gain>".into(),
            comments: String::new(),
        }],
    }
}

#[test]
fn rejected_master_gain_definition_revokes_preview_until_undo() {
    let (mut history, mut live, queue, _, owner) = gain_pass();
    let plan = live.plan.clone();
    let channel = plan
        .controls
        .iter()
        .find(|control| control.owner == owner)
        .unwrap()
        .channel
        .clone();
    // The worker has not yet drained this valid, earlier committed value.
    assert!(perform(&mut history, master_gain_edit(&owner, 0.375)));
    commit(&history, &mut live, false);
    let mut player = crate::engine::Player::default();
    player.position = Some(0.5);
    player.live = Some(live);
    let targets = || vec![(owner.clone(), "Gain-gain".into(), 0.25)];
    let preview = |doc: &ProjectDocument, player: &crate::engine::Player| {
        player.preview(doc.document_id(), doc.revision(), targets())
    };
    let stale = preview(history.document(), &player).unwrap();
    assert!(perform(&mut history, crossed_lanes(owner.clone())));
    let live = player.live.as_mut().unwrap();
    assert!(live.commit(history.document(), history.live_change(false).unwrap()));
    assert!(queue.take_notice().is_some());
    assert!(
        live.state
            .preview_values(&owner, "Gain-gain", 0.25)
            .is_err()
    );
    assert!(!stale.update(targets()));
    assert!(preview(history.document(), &player).is_none());

    let mut writes = vec![];
    Delivery::default()
        .drain(&plan, &queue, |write| {
            let Write::Controls(values) = write else {
                panic!("rejected definition reached the worker")
            };
            writes.extend(values);
            Ok(())
        })
        .unwrap();
    assert_eq!(writes, [(channel.clone(), 0.375)]);

    history.travel(false).unwrap().unwrap();
    let live = player.live.as_mut().unwrap();
    commit(&history, live, true);
    accept(&queue);
    let restored = live
        .state
        .preview_values(&owner, "Gain-gain", 0.25)
        .unwrap();
    assert_eq!(restored.len(), 1);
    assert_eq!(restored[0].channel, channel);
    assert!(preview(history.document(), &player).is_some());
    assert!(!stale.update(targets()));
}

#[test]
fn crossed_lanes_before_routing_admission_block_previews_and_later_knob_writes() {
    let (mut history, mut live, startup, _, owner) = prepare_gain();
    let MixerStartup::Routing(layout, _, state) = &startup else {
        unreachable!()
    };
    live.routed = Some((layout.clone(), state.clone()));
    let queue = live.queue();
    queue.await_mixer();
    assert!(perform(&mut history, crossed_lanes(owner.clone())));
    assert!(live.commit(history.document(), history.live_change(false).unwrap()));
    assert!(queue.take_notice().is_some());
    assert!(
        live.state
            .preview_values(&owner, "Gain-gain", 0.25)
            .is_err()
    );

    // The startup queue must also reject a committed edit made before admission.
    assert!(perform(&mut history, master_gain_edit(&owner, 0.375)));
    live.commit(history.document(), history.live_change(false).unwrap());
    queue.activate_mixer(&startup);
    assert!(
        live.state
            .preview_values(&owner, "Gain-gain", 0.25)
            .is_err()
    );
    assert!(perform(&mut history, master_gain_edit(&owner, 0.25)));
    live.commit(history.document(), history.live_change(false).unwrap());
    assert!(
        live.state
            .preview_values(&owner, "Gain-gain", 0.25)
            .is_err()
    );
    while matches!(queue.lock().pending.front(), Some(Pending::Routing(_))) {
        queue
            .deliver_routing_with(pop(&queue), &Log::default(), |candidate, _| {
                assert!(candidate.gates_only());
                Err(DeliveryError::Rejected("incompatible owner".into()))
            })
            .unwrap();
    }
    Delivery::default()
        .drain(&live.plan, &queue, |_| panic!("unqualified gain write"))
        .unwrap();
}
