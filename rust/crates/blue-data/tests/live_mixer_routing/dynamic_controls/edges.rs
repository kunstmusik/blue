//! Ordinary Score, without processors. Exercise the same edges both as live
//! additions and as compiled owners after reopening the saved project.
use super::*;
use blue_data::project::{
    DynamicMixerKind, EditError, LiveMixerRoutingOwners, LiveMixerRoutingStartup, MixerRoutingIssue,
};

#[derive(Clone, Copy)]
enum Case {
    Main,
    Pre,
    Post,
    Disabled,
    Outgoing,
    Combined,
}

fn connect(doc: &mut ProjectDocument, case: Case) {
    mix(doc, MixerEdit::AddSubchannel {});
    let [source, downstream, room, _] = doc.mixer_snapshot().channels.try_into().unwrap();
    mix(
        doc,
        MixerEdit::SetChannelLevel {
            target: room.id.clone(),
            level: -9.,
        },
    );
    if matches!(case, Case::Main | Case::Outgoing | Case::Combined) {
        mix(
            doc,
            MixerEdit::SetOutput {
                target: source.id,
                destination: room.id.clone(),
            },
        );
    }
    let mut send = |index: usize, tap: MixerTap, destination: &str, amount, enabled: bool| {
        let channel = doc.mixer_snapshot().channels[index].id.clone();
        mix(
            doc,
            MixerEdit::AddSend {
                channel,
                tap,
                destination: destination.into(),
            },
        );
        let strip = &doc.mixer_snapshot().channels[index];
        let entry = match tap {
            MixerTap::Pre => strip.pre.last(),
            MixerTap::Post => strip.post.last(),
        }
        .unwrap();
        let target = entry.id.clone();
        if entry.send.as_ref().unwrap().amount != amount {
            mix(
                doc,
                MixerEdit::SetSendAmount {
                    target: target.clone(),
                    amount,
                },
            );
        }
        if !enabled {
            mix(doc, MixerEdit::SetEntryEnabled { target, enabled });
        }
    };
    if matches!(case, Case::Pre | Case::Combined) {
        send(0, MixerTap::Pre, &room.id, 0.25, true);
    }
    if matches!(case, Case::Post | Case::Combined) {
        send(0, MixerTap::Post, &room.id, 0.125, true);
    }
    if matches!(case, Case::Combined) {
        // Only the two outer Sends change destination on removal.
        send(0, MixerTap::Post, &downstream.id, 0.0625, true);
        send(0, MixerTap::Post, &room.id, 0.1875, true);
    }
    if matches!(case, Case::Disabled | Case::Combined) {
        send(0, MixerTap::Pre, &room.id, 0.375, false);
    }
    if matches!(case, Case::Outgoing | Case::Combined) {
        send(2, MixerTap::Pre, &downstream.id, 0.125, true);
        send(2, MixerTap::Post, &downstream.id, 0.5, true);
        if matches!(case, Case::Combined) {
            send(2, MixerTap::Post, &downstream.id, 0.25, false);
        }
    }
}

// The logical Master moves in the document while its physical slot stays
// fixed. Compare every physical tap, including empty and retired sites.
fn resolve(
    doc: &ProjectDocument,
    startup: &LiveMixerRoutingStartup,
    owners: &LiveMixerRoutingOwners,
) -> (LiveMixerRoutingGraph, LiveMixerRoutingOwners) {
    let mut update = doc.live_mixer_routing_update(startup).unwrap();
    let next = update.resolve_dynamic(owners, 256, 1024).unwrap();
    let graph = update.graph();
    let channels = doc.mixer_snapshot().channels;
    let slot = |id: &str| {
        let index = channels.iter().position(|c| c.id == id).unwrap();
        graph.strips[index].slot
    };
    assert_eq!(graph.strips.len(), channels.len());
    assert_eq!(
        graph.strips.last().unwrap(),
        startup.graph.strips.last().unwrap()
    );
    let mut chains = vec![Vec::new(); graph.chains.len()];
    let mut sends = graph.sends.iter();
    for (strip, channel) in graph.strips.iter().zip(&channels) {
        assert_eq!(strip.gate, 1.);
        if strip.role != 2 {
            assert_eq!(strip.output, slot(channel.output_target.as_ref().unwrap()));
        }
        for (tap, entries) in [&channel.pre, &channel.post].into_iter().enumerate() {
            for entry in entries {
                let send = sends.next().unwrap();
                let model = entry.send.as_ref().unwrap();
                let target = next
                    .controls()
                    .iter()
                    .find(|t| t.owner == entry.id)
                    .unwrap();
                assert_eq!(target.kind, DynamicMixerKind::Send);
                assert_eq!(target.parameter_id, model.parameter_id);
                assert_eq!(target.amount, model.amount);
                assert_eq!(target.token, send.token);
                assert_eq!(target.incarnation, send.incarnation);
                assert_eq!(send.destination, slot(model.destination.as_ref().unwrap()));
                assert_eq!(send.amount, model.amount);
                assert_eq!(send.enabled, entry.enabled);
                assert_eq!(send.gate, if entry.enabled { 1. } else { 0. });
                chains[usize::from(strip.slot) * 2 + tap].push(send.token);
            }
        }
    }
    assert!(sends.next().is_none());
    assert_eq!(graph.chains, chains);
    (graph.clone(), next)
}

fn exercise(
    mut doc: ProjectDocument,
    startup: LiveMixerRoutingStartup,
    initial: LiveMixerRoutingOwners,
) {
    let saved = doc.history_state();
    let original = doc.mixer_snapshot();
    let [source, downstream, room, master] = original.channels.as_slice() else {
        unreachable!()
    };
    let downstream_level = initial
        .controls()
        .iter()
        .find(|t| t.owner == downstream.id)
        .cloned();
    let (mut full, mut owners) = resolve(&doc, &startup, &initial);
    let stale = doc.mixer_patch(MixerEdit::SetChannelLevel {
        target: room.id.clone(),
        level: -3.,
    });
    let mut redo = None;
    let mut reduced = None;
    for _ in 0..2 {
        let revision = doc.revision();
        let mut obsolete = doc.live_mixer_routing_update(&startup).unwrap();
        let change = match redo.take() {
            None => mix(
                &mut doc,
                MixerEdit::RemoveSubchannel {
                    target: room.id.clone(),
                },
            ),
            Some(inverse) => doc.replay(&inverse).unwrap(),
        };
        assert_eq!(change.inverse.live_edit(), Some(LiveEdit::MixerStructure));
        assert_eq!(doc.revision(), revision + 1);
        assert_ne!(doc.history_state(), saved);
        let [survivor, other, last] = doc.mixer_snapshot().channels.try_into().unwrap();
        assert_eq!(survivor.id, source.id);
        assert_eq!(other.id, downstream.id);
        assert_eq!(last.id, master.id);
        assert_eq!(survivor.output_target.as_ref(), Some(&master.id));
        for (entries, before) in [(&survivor.pre, &source.pre), (&survivor.post, &source.post)] {
            let mut expected = before.clone();
            for entry in &mut expected {
                let send = entry.send.as_mut().unwrap();
                if send.destination.as_ref() == Some(&room.id) {
                    entry.name.clone_from(&master.name);
                    send.destination = Some(master.id.clone());
                }
            }
            assert_eq!(entries, &expected);
        }
        let (small, gone) = resolve(&doc, &startup, &owners);
        assert!(obsolete.resolve_dynamic(&gone, 256, 1024).is_err());
        assert_eq!(
            gone.controls().len(),
            survivor.pre.len() + survivor.post.len() + usize::from(downstream_level.is_some())
        );
        assert_eq!(
            gone.controls().iter().find(|t| t.owner == downstream.id),
            downstream_level.as_ref()
        );
        assert!(
            gone.controls()
                .iter()
                .all(|t| owners.controls().contains(t))
        );
        let xml = doc.project().unwrap().checked_save_xml().unwrap();
        let small_send_count = small.sends.len();
        let snapshot = (doc.history_state(), small, xml);
        if let Some(previous) = &reduced {
            assert_eq!(previous, &snapshot);
        } else {
            let reopened = load(&snapshot.2, "removed");
            assert_eq!(doc.to_disk_csd().unwrap(), reopened.to_disk_csd().unwrap());
            reduced = Some(snapshot);
        }

        redo = Some(doc.replay(&change.inverse).unwrap().inverse);
        assert_eq!(
            doc.submit(ProjectOperation::Mixer(stale.clone()))
                .unwrap_err(),
            EditError::StaleRevision
        );
        if !room.pre.is_empty() {
            let cycle = doc.mixer_patch(MixerEdit::SetOutput {
                target: downstream.id.clone(),
                destination: room.id.clone(),
            });
            assert_eq!(
                doc.submit(ProjectOperation::Mixer(cycle)).unwrap_err(),
                EditError::MixerRouting(MixerRoutingIssue::Feedback)
            );
        }
        assert_eq!(doc.revision(), revision + 2);
        assert_eq!(doc.history_state(), saved);
        assert_eq!(doc.mixer_snapshot(), original);
        let (restored, active) = resolve(&doc, &startup, &gone);
        assert!(restored.strips[2].incarnation > full.strips[2].incarnation);
        full.strips[2].incarnation = restored.strips[2].incarnation;
        for (old, new) in full
            .sends
            .iter_mut()
            .zip(&restored.sends)
            .skip(small_send_count)
        {
            assert!(new.incarnation > old.incarnation);
            old.incarnation = new.incarnation;
        }
        assert_eq!(restored, full);
        assert_eq!(active.controls().len(), owners.controls().len());
        for (old, new) in owners.controls().iter().zip(active.controls()) {
            if gone.controls().contains(old) {
                assert_eq!(new, old);
            } else {
                assert!(new.incarnation > old.incarnation);
                let mut expected = old.clone();
                expected.incarnation = new.incarnation;
                assert_eq!(new, &expected);
            }
        }
        owners = active;
    }
}

fn check(case: Case) {
    let mut doc = dry();
    let startup = doc
        .prepare_cold_mixer_routing(&doc.to_realtime_engine_plan().unwrap())
        .unwrap();
    mix(&mut doc, MixerEdit::AddSubchannel {});
    let (_, added) = resolve(&doc, &startup, &startup.dynamic_owners().unwrap());
    let target = doc.mixer_snapshot().channels[1].id.clone();
    mix(&mut doc, MixerEdit::SetChannelLevel { target, level: -6. });
    let (_, initial) = resolve(&doc, &startup, &added);
    connect(&mut doc, case);
    let saved = load(&doc.project().unwrap().checked_save_xml().unwrap(), "saved");
    assert_eq!(doc.to_disk_csd().unwrap(), saved.to_disk_csd().unwrap());
    exercise(doc, startup, initial);
    let plan = saved.to_realtime_engine_plan().unwrap();
    if matches!(case, Case::Outgoing | Case::Combined) {
        assert!(saved.prepare_live_mixer_startup(&plan).is_err());
        assert!(saved.prepare_live_mixer_routing(&plan).is_err());
    }
    let compiled = saved.prepare_cold_mixer_routing(&plan).unwrap();
    let owners = compiled.dynamic_owners().unwrap();
    exercise(saved, compiled, owners);
}

#[test]
fn outgoing_pre_does_not_allow_a_third_source_pre_at_startup() {
    let mut doc = dry();
    mix(&mut doc, MixerEdit::AddSubchannel {});
    connect(&mut doc, Case::Combined);
    let plan = doc.to_realtime_engine_plan().unwrap();
    doc.prepare_cold_mixer_routing(&plan).unwrap();
    let [source, downstream, room, _] = doc.mixer_snapshot().channels.try_into().unwrap();
    assert_eq!(source.pre.len(), 2);
    assert_eq!(room.pre.len(), 1);
    let change = mix(
        &mut doc,
        MixerEdit::AddSend {
            channel: source.id,
            tap: MixerTap::Pre,
            destination: downstream.id,
        },
    );
    let plan = doc.to_realtime_engine_plan().unwrap();
    assert!(doc.prepare_cold_mixer_routing(&plan).is_err());
    doc.replay(&change.inverse).unwrap();
    doc.prepare_cold_mixer_routing(&doc.to_realtime_engine_plan().unwrap())
        .unwrap();
}

#[test]
fn separate_main_and_send_paths() {
    for case in [
        Case::Main,
        Case::Pre,
        Case::Post,
        Case::Disabled,
        Case::Outgoing,
    ] {
        check(case);
    }
}

#[test]
fn multiple_inputs_and_outgoing_sends() {
    check(Case::Combined);
}
