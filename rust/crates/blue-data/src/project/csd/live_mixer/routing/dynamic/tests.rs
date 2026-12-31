use super::*;
use crate::project::{
    InstrumentEdit, MixerChannelKind, MixerEdit, ProjectChange, ProjectEdit, ProjectOperation,
};

const STUDY: &str = include_str!("../../../../../../../../fixtures/live-send-study.blue");

fn load(xml: &str) -> ProjectDocument {
    let mut doc = ProjectDocument::default();
    let report = doc.load_xml(xml, "study.blue", "dynamic");
    assert!(report.ok, "{report:?}");
    doc
}

fn startup(doc: &ProjectDocument) -> LiveMixerRoutingStartup {
    doc.prepare_dynamic_mixer_routing(&doc.to_realtime_engine_plan().unwrap())
        .unwrap()
}

fn edit(doc: &mut ProjectDocument, edit: MixerEdit) -> ProjectChange {
    doc.submit(ProjectOperation::Mixer(doc.mixer_patch(edit)))
        .unwrap()
        .unwrap()
}

fn bus(doc: &ProjectDocument, index: usize) -> String {
    doc.mixer_channel_id_at(MixerChannelKind::Submix, Some(index))
        .unwrap()
}

fn resolve(
    doc: &ProjectDocument,
    startup: &LiveMixerRoutingStartup,
    owners: &LiveMixerRoutingOwners,
) -> (LiveMixerRoutingGraph, LiveMixerRoutingOwners) {
    let mut candidate = doc.live_mixer_routing_update(startup).unwrap();
    let next = candidate.resolve_dynamic(owners, 256, 1024).unwrap();
    assert!(candidate.graph().valid_dynamic_layout());
    assert_eq!(
        candidate.strip_mutes().len(),
        candidate.graph().strips.len()
    );
    assert!(candidate.resolve_dynamic(owners, 256, 1024).is_err());
    (candidate.graph().clone(), next)
}

#[test]
fn fresh_return_uses_a_spare_slot_and_undo_starts_a_new_lifetime() {
    let mut xml = STUDY.to_owned();
    let start = xml.find("<effectsChain bin=\"post\">").unwrap();
    let end = xml.find("    <channel>\n      <name>Master").unwrap();
    xml.replace_range(start..end, "</channel></channelList>");
    let mut doc = load(&xml);
    let startup = startup(&doc);
    let initial = startup.dynamic_owners().unwrap();
    assert_eq!(startup.post_site, 3);
    assert!(startup.graph.sends.is_empty());
    let source = doc
        .mixer_channel_id_at(MixerChannelKind::Source, Some(0))
        .unwrap();
    edit(&mut doc, MixerEdit::AddSubchannel {});
    let destination = bus(&doc, 0);
    edit(
        &mut doc,
        MixerEdit::SetOutput {
            target: source.clone(),
            destination: destination.clone(),
        },
    );
    edit(
        &mut doc,
        MixerEdit::AddSend {
            channel: source,
            tap: MixerTap::Pre,
            destination: destination.clone(),
        },
    );
    let mut attempt = doc.live_mixer_routing_update(&startup).unwrap();
    let logical = attempt.graph().clone();
    assert!(attempt.resolve_dynamic(&initial, 2, 1).is_err());
    assert!(attempt.resolve_dynamic(&initial, 3, 0).is_err());
    assert_eq!(*attempt.graph(), logical);
    let mut exhausted = initial.clone();
    exhausted.last_incarnation = u64::MAX - 1;
    assert!(attempt.resolve_dynamic(&exhausted, 3, 1).is_err());
    attempt.resolve_dynamic(&initial, 3, 1).unwrap();
    // A refused attempt does not consume slots, keys or incarnations.
    let (added, owners) = resolve(&doc, &startup, &initial);
    assert_eq!(*attempt.graph(), added);
    assert_eq!(added.strips[0].output, 2);
    assert_eq!(added.strips[1].slot, 2);
    assert_eq!(added.strips[1].output, 1);
    assert_eq!(added.strips[2], startup.graph.strips[1]);
    assert_eq!(added.sends[0].destination, 2);
    assert!(initial.controls().is_empty());
    let level = target(&owners, &destination);
    assert_eq!(level.kind, DynamicMixerKind::Level);
    assert_eq!(
        level.parameter_id,
        doc.mixer_control_parameter_id(&destination, None).unwrap()
    );
    assert_eq!(level.token, added.strips[1].slot);
    assert_eq!(level.incarnation, added.strips[1].incarnation);
    assert_eq!(level.amount, added.strips[1].level_db);
    let removal = edit(
        &mut doc,
        MixerEdit::RemoveSubchannel {
            target: destination,
        },
    );
    let (removed, retired) = resolve(&doc, &startup, &owners);
    assert_eq!(removed.strips, startup.graph.strips);
    assert_eq!(retired.controls().len(), 1);
    assert_eq!(retired.controls()[0].kind, DynamicMixerKind::Send);
    assert_eq!(removed.sends[0].destination, 1);
    assert_eq!(removed.sends[0].incarnation, added.sends[0].incarnation);
    let redo = doc.replay(&removal.inverse).unwrap();
    let (restored, active) = resolve(&doc, &startup, &retired);
    assert_eq!(restored.sends, added.sends);
    let revived = target(&active, &level.owner);
    assert_eq!(revived.parameter_id, level.parameter_id);
    assert_eq!(revived.incarnation, restored.strips[1].incarnation);
    assert_ne!(revived.incarnation, level.incarnation);
    assert!(restored.strips[1].incarnation > added.strips[1].incarnation);
    doc.replay(&redo.inverse).unwrap();
    assert_eq!(resolve(&doc, &startup, &active).0, removed);
}

#[test]
fn independent_duplicates_reorder_and_move_between_taps_and_strips() {
    let mut doc = load(STUDY);
    let startup = startup(&doc);
    let owners = startup.dynamic_owners().unwrap();
    let source = &doc.mixer_snapshot().channels[0];
    let original = source.post[0].id.clone();
    assert_eq!(owners.controls().len(), 2);
    assert!(
        owners
            .controls()
            .iter()
            .all(|t| t.kind == DynamicMixerKind::Send)
    );
    let compiled = target(&owners, &original).clone();
    assert_eq!(compiled.token, 1024);
    assert_eq!(
        compiled.parameter_id,
        source.post[0].send.as_ref().unwrap().parameter_id
    );
    edit(
        &mut doc,
        MixerEdit::DuplicateSend {
            target: original.clone(),
        },
    );
    let copy = doc.mixer_snapshot().channels[0].post[1].id.clone();
    let (added, owners) = resolve(&doc, &startup, &owners);
    assert_eq!(added.chains[1], [1024, 1026]);
    let duplicate = target(&owners, &copy).clone();
    assert_eq!(duplicate.token, 1026);
    assert_ne!(duplicate.parameter_id, compiled.parameter_id);
    edit(
        &mut doc,
        MixerEdit::MoveEntry {
            target: copy.clone(),
            tap: MixerTap::Post,
            index: 0,
        },
    );
    let (moved, owners) = resolve(&doc, &startup, &owners);
    assert_eq!(moved.chains[1], [1026, 1024]);
    assert_eq!(target(&owners, &copy), &duplicate);
    assert_eq!(target(&owners, &original), &compiled);
    let delay = bus(&doc, 1);
    edit(
        &mut doc,
        MixerEdit::MoveSend {
            target: copy,
            channel: delay,
            tap: MixerTap::Pre,
        },
    );
    let (across, owners) = resolve(&doc, &startup, &owners);
    assert_eq!(across.chains[4], [1026]);
    assert_eq!(target(&owners, &duplicate.owner), &duplicate);
    assert_eq!(across.sends[2], added.sends[1]);
    let change = edit(&mut doc, MixerEdit::RemoveEntry { target: original });
    let (removed, owners) = resolve(&doc, &startup, &owners);
    assert!(removed.chains[1].is_empty());
    doc.replay(&change.inverse).unwrap();
    assert!(owners.controls().iter().all(|t| t.owner != compiled.owner));
    let (restored, active) = resolve(&doc, &startup, &owners);
    let current = target(&active, &compiled.owner);
    assert_eq!(current.token, compiled.token);
    assert_eq!(current.parameter_id, compiled.parameter_id);
    assert_ne!(current.incarnation, compiled.incarnation);
    assert_eq!(restored.chains, across.chains);
    assert_eq!(restored.sends[0].token, 1024);
    assert!(restored.sends[0].incarnation > 1);
    assert_eq!(restored.sends[1..], across.sends[1..]);
}

#[test]
fn reject_tampering_cross_binding_and_disabled_feedback() {
    let doc = load(STUDY);
    let plan = doc.to_realtime_engine_plan().unwrap();
    let mut startup = doc.prepare_dynamic_mixer_routing(&plan).unwrap();
    let second = doc.prepare_dynamic_mixer_routing(&plan).unwrap();
    let fixed = doc.prepare_live_mixer_routing(&plan).unwrap();
    assert!(fixed.dynamic_owners().is_none());
    let mut candidate = doc.live_mixer_routing_update(&startup).unwrap();
    assert!(
        candidate
            .resolve_dynamic(&second.dynamic_owners().unwrap(), 256, 1024)
            .is_err()
    );
    assert!(
        candidate
            .resolve_confirmed_routes(&startup.graph, startup.strip_mutes(), false)
            .is_err()
    );
    let mut invalid = startup.graph.clone();
    assert!(!invalid.sends[1].enabled);
    invalid.sends[1].destination = 2;
    assert!(!invalid.valid_dynamic_layout());
    let mut alien = startup.graph.clone();
    alien.chains[20].push(1024);
    assert!(!alien.valid_dynamic_layout());
    startup.graph.strips[0].level_db = -12.;
    assert!(!startup.matches_plan(&plan));
    assert!(startup.dynamic_owners().is_none());
    assert!(doc.live_mixer_routing_update(&startup).is_err());
}

#[test]
fn installed_direct_writer_survives_an_authored_code_edit() {
    let writer = "ga_bluesub_Room_0 += aTone\n";
    let mut doc = load(&STUDY.replace("blueMixerOut", &format!("{writer}blueMixerOut")));
    let startup = startup(&doc);
    let owner = doc.instrument_targets().remove(0);
    let patch = doc.patch(
        None,
        ProjectEdit {
            instrument: Some(InstrumentEdit {
                target: owner.id,
                text: owner.text.unwrap().replace(writer, ""),
                ..Default::default()
            }),
            ..Default::default()
        },
    );
    doc.submit(ProjectOperation::Text(patch)).unwrap().unwrap();
    let target = bus(&doc, 0);
    edit(&mut doc, MixerEdit::RemoveSubchannel { target });
    assert!(doc.live_mixer_routing_update(&startup).is_err());
}

const TERMINAL: &str = include_str!("../../../../../../../../fixtures/live-terminal-return.blue");

fn reject_removal(
    doc: &ProjectDocument,
    startup: &LiveMixerRoutingStartup,
    owners: &LiveMixerRoutingOwners,
) {
    let mut candidate = doc.live_mixer_routing_update(startup).unwrap();
    let before = candidate.graph().clone();
    assert!(candidate.resolve_dynamic(owners, 256, 1024).is_err());
    assert_eq!(*candidate.graph(), before);
}

#[test]
fn removal_does_not_adopt_a_refused_send_or_gate_change() {
    let initial = load(TERMINAL);
    let ids = initial.mixer_snapshot().channels;
    let send = &ids[0].post[0].id;
    for change in [
        MixerEdit::MoveEntry {
            target: send.clone(),
            tap: MixerTap::Pre,
            index: 0,
        },
        MixerEdit::SetSendAmount {
            target: send.clone(),
            amount: 0.5,
        },
        MixerEdit::SetEntryEnabled {
            target: send.clone(),
            enabled: false,
        },
        MixerEdit::DuplicateSend {
            target: send.clone(),
        },
        MixerEdit::RemoveEntry {
            target: send.clone(),
        },
        MixerEdit::SetChannelGates {
            target: ids[0].id.clone(),
            muted: Some(true),
            solo: None,
        },
        // The sole source already reaches Master. Solo can leave the
        // numerical gate image unchanged but still changes ownership.
        MixerEdit::SetChannelGates {
            target: ids[0].id.clone(),
            muted: None,
            solo: Some(true),
        },
    ] {
        let mut doc = initial.clone();
        let startup = startup(&doc);
        let confirmed = startup.dynamic_owners().unwrap();
        edit(&mut doc, change);
        let (_, proposed) = resolve(&doc, &startup, &confirmed);
        let target = bus(&doc, 0);
        edit(&mut doc, MixerEdit::RemoveSubchannel { target });
        // Refusal leaves the old graph authoritative. Accepting the first
        // request instead permits the same removal without changing the tap.
        reject_removal(&doc, &startup, &confirmed);
        let (next, _) = resolve(&doc, &startup, &proposed);
        assert_eq!(next.chains[0..2], proposed.confirmed.graph.chains[0..2]);
    }
}

#[test]
fn active_subchannels_report_authored_order_and_each_confirmed_lifetime() {
    let mut doc = load(STUDY);
    let layout = startup(&doc);
    let initial = layout.dynamic_owners().unwrap();
    let room = bus(&doc, 0);
    let delay = bus(&doc, 1);
    assert_eq!(
        initial.active_subchannels().collect::<Vec<_>>(),
        [
            (room.as_str(), 1, SLOT_EPOCH),
            (delay.as_str(), 2, SLOT_EPOCH),
        ]
    );
    assert!(initial.fresh_returns().next().is_none());
    let removal = edit(
        &mut doc,
        MixerEdit::RemoveSubchannel {
            target: room.clone(),
        },
    );
    let (_, reduced) = resolve(&doc, &layout, &initial);
    assert_eq!(
        reduced.active_subchannels().collect::<Vec<_>>(),
        [(delay.as_str(), 2, SLOT_EPOCH)]
    );
    doc.replay(&removal.inverse).unwrap();
    let (graph, restored) = resolve(&doc, &layout, &reduced);
    let fresh = graph.strips[1].incarnation;
    assert!(fresh > SLOT_EPOCH);
    assert_eq!(
        restored.active_subchannels().collect::<Vec<_>>(),
        [(room.as_str(), 1, fresh), (delay.as_str(), 2, SLOT_EPOCH),]
    );
    assert_eq!(
        restored.fresh_returns().collect::<Vec<_>>(),
        [(room.as_str(), 1, fresh)]
    );
}

#[test]
fn removal_retires_only_the_return_and_its_own_taps() {
    let mut doc = load(STUDY);
    let startup = startup(&doc);
    let owners = startup.dynamic_owners().unwrap();
    let [source, room, delay, master] = doc.mixer_snapshot().channels.try_into().unwrap();
    // Compiled level publications are independent of route confirmation.
    edit(
        &mut doc,
        MixerEdit::SetChannelLevel {
            target: source.id,
            level: -4.,
        },
    );
    let removal = edit(&mut doc, MixerEdit::RemoveSubchannel { target: room.id });
    let (removed, gone) = resolve(&doc, &startup, &owners);
    assert!(removed.chains[3].is_empty());
    assert_eq!(removed.sends.len(), 1);
    assert_eq!(removed.sends[0].destination, 3);
    assert_eq!(removed.strips[1].output, 3);
    assert_eq!(removed.strips[0].level_db, -4.);
    let redo = doc.replay(&removal.inverse).unwrap();
    let (restored, live) = resolve(&doc, &startup, &gone);
    assert_eq!(restored.sends[1].token, 1025);
    assert!(!restored.sends[1].enabled);
    assert!(restored.sends[1].incarnation > 1);
    assert_eq!(restored.sends[0], startup.graph.sends[0]);
    doc.replay(&redo.inverse).unwrap();
    edit(&mut doc, MixerEdit::RemoveSubchannel { target: delay.id });
    reject_removal(&doc, &startup, &live);
    assert_eq!(doc.mixer_snapshot().channels[1].id, master.id);
}

#[test]
fn removal_cannot_bypass_a_confirmed_closed_return_or_replace_it_in_one_step() {
    let mut doc = load(TERMINAL);
    let startup = startup(&doc);
    let owners = startup.dynamic_owners().unwrap();
    let target = bus(&doc, 0);
    edit(
        &mut doc,
        MixerEdit::SetChannelGates {
            target: target.clone(),
            muted: Some(true),
            solo: None,
        },
    );
    let (_, muted) = resolve(&doc, &startup, &owners);
    edit(&mut doc, MixerEdit::RemoveSubchannel { target });
    reject_removal(&doc, &startup, &muted);
    edit(&mut doc, MixerEdit::AddSubchannel {});
    reject_removal(&doc, &startup, &owners);
}

#[test]
fn authored_route_opcodes_cannot_advance_the_companion_gate_twice() {
    let doc = load(&STUDY.replace("blueMixerOut", "kBad blueMixerRouteBegin\nblueMixerOut"));
    let plan = doc.to_realtime_engine_plan().unwrap();
    let failure = doc.prepare_dynamic_mixer_routing(&plan).unwrap_err();
    assert!(failure.to_string().contains("reserved"), "{failure}");
}

fn target<'a>(owners: &'a LiveMixerRoutingOwners, owner: &str) -> &'a DynamicMixerTarget {
    owners
        .controls()
        .iter()
        .find(|control| control.owner == owner)
        .unwrap()
}

#[test]
fn gate_only_preserves_confirmed_amount_and_reusing_a_slot_rebinds_it() {
    let mut doc = load(STUDY);
    let startup = startup(&doc);
    let initial = startup.dynamic_owners().unwrap();
    let source = doc.mixer_snapshot().channels[0].clone();
    let add = MixerEdit::DuplicateSend {
        target: source.post[0].id.clone(),
    };
    edit(&mut doc, add.clone());
    let copy = doc.mixer_snapshot().channels[0].post[1].id.clone();
    let (_, added) = resolve(&doc, &startup, &initial);
    let old = target(&added, &copy);
    edit(
        &mut doc,
        MixerEdit::SetSendAmount {
            target: copy.clone(),
            amount: 0.6,
        },
    );
    edit(
        &mut doc,
        MixerEdit::SetChannelGates {
            target: source.id,
            muted: Some(true),
            solo: None,
        },
    );
    let mut gates = doc.live_mixer_routing_gates(&startup).unwrap();
    let muted = gates.resolve_dynamic(&added, 256, 1024).unwrap();
    assert_eq!(muted.controls(), added.controls());
    let (_, updated) = resolve(&doc, &startup, &muted);
    assert_eq!(target(&updated, &copy).amount, 0.6);
    assert_eq!(old.amount, 0.25);
    edit(&mut doc, MixerEdit::RemoveEntry { target: copy });
    let (_, removed) = resolve(&doc, &startup, &updated);
    edit(&mut doc, add);
    let (_, fresh) = resolve(&doc, &startup, &removed);
    let new = target(&fresh, &doc.mixer_snapshot().channels[0].post[1].id);
    assert_eq!(new.token, old.token);
    assert_ne!(new.owner, old.owner);
    assert_ne!(new.incarnation, old.incarnation);
}

#[test]
fn restored_legacy_returns_only_offer_previews_that_can_be_cancelled() {
    for (level, eligible) in [(13., false), (-97., false), (12., true), (-96., true)] {
        let mut doc =
            load(&STUDY.replace("<level>-12</level>", &format!("<level>{level}</level>")));
        let target = bus(&doc, 1);
        let removal = edit(
            &mut doc,
            MixerEdit::RemoveSubchannel {
                target: target.clone(),
            },
        );
        let layout = startup(&doc);
        let start = layout.dynamic_owners().unwrap();
        doc.replay(&removal.inverse).unwrap();
        let (graph, restored) = resolve(&doc, &layout, &start);
        assert!(
            graph
                .strips
                .iter()
                .any(|s| s.role == 1 && s.level_db == level)
        );
        assert_eq!(
            restored
                .controls()
                .iter()
                .any(|c| c.owner == target && c.amount == level),
            eligible,
            "{level} dB"
        );
    }
}

mod cold_moves;
mod warm_moves;
