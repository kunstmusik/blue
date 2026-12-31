//! Ordinary Score counterpart of Electron's two Post Sends and FX1 Pre rack.
use super::*;
use blue_data::project::{
    AutomationEdit, InstrumentEdit, LiveMixerRoutingOwners, LiveMixerRoutingStartup, ProjectEdit,
};

const DELAY: &str = "aout1 delay ain1, .005\naout2 delay ain2, .005";
const GAIN: &str = "aout1 = ain1 * 0.25\naout2 = ain2 * 0.25";

fn add(doc: &mut ProjectDocument, channel: usize, code: &str) {
    let channel = doc.mixer_snapshot().channels[channel].id.clone();
    mix(
        doc,
        MixerEdit::AddEffect {
            channel,
            tap: MixerTap::Pre,
            edits: vec![EffectEdit::Definition {
                name: "Stereo".into(),
                inputs: 2,
                outputs: 2,
                modern: true,
                code: code.into(),
                comments: String::new(),
            }],
        },
    );
}

fn saved(survivor: bool) -> ProjectDocument {
    let mut xml = include_str!("../../../../fixtures/live-send-study.blue").to_owned();
    let start = xml.find("<instrumentAssignment").unwrap();
    let end = xml.find("</arrangement>").unwrap();
    let second = xml[start..end]
        .replace("arrangementId=\"1\"", "arrangementId=\"2\"")
        .replace("440", "330");
    xml.insert_str(end, &second);
    let start = xml.find("<channel>").unwrap();
    let end = xml.find("    </channelList>").unwrap();
    let first = xml[start..end].replace("0.25", "0.5");
    let second = first.replace("<name>1</name>", "<name>2</name>");
    xml.replace_range(
        start..end,
        &format!(
            "{}{second}",
            first.replace("<level>0</level>", "<level>-6</level>")
        ),
    );
    let start = xml.find("<channel><name>Room").unwrap();
    let end = xml[start..].find("</channelList>").unwrap() + start;
    xml.replace_range(
        start..end,
        "<channel><name>Room</name><outChannel>Master</outChannel><level>0</level></channel>",
    );
    let mut doc = load(&xml, "study");
    add(&mut doc, 2, GAIN);
    if survivor {
        add(&mut doc, 3, DELAY);
    }
    load(&doc.project().unwrap().checked_save_xml().unwrap(), "saved")
}

fn prepare(doc: &ProjectDocument) -> LiveMixerRoutingStartup {
    let startup = doc
        .prepare_cold_mixer_routing(&doc.to_realtime_engine_plan().unwrap())
        .unwrap();
    assert_eq!(startup.cold_delay_layout(), Some((44100, 64)));
    startup
}

fn resolve(
    doc: &ProjectDocument,
    startup: &LiveMixerRoutingStartup,
    owners: &LiveMixerRoutingOwners,
) -> (LiveMixerRoutingGraph, LiveMixerRoutingOwners) {
    let mut update = doc.live_mixer_routing_update(startup).unwrap();
    let next = update.resolve_dynamic(owners, 256, 1024).unwrap();
    assert!(next.matches_cold_inserts(&update));
    assert!(update.graph().valid_dynamic_layout());
    (update.graph().clone(), next)
}

fn installed(
    survivor: bool,
) -> (
    ProjectDocument,
    LiveMixerRoutingStartup,
    LiveMixerRoutingOwners,
) {
    let mut doc = saved(survivor);
    let startup = prepare(&doc);
    add(&mut doc, 2, DELAY);
    let (_, owners) = resolve(&doc, &startup, &startup.dynamic_owners().unwrap());
    let target = doc.mixer_snapshot().channels[2].pre[0].id.clone();
    mix(
        &mut doc,
        MixerEdit::SetEntryEnabled {
            target,
            enabled: false,
        },
    );
    let (_, owners) = resolve(&doc, &startup, &owners);
    (doc, startup, owners)
}

#[test]
fn direct_taps_are_unity_only_for_exact_independent_inputs() {
    let base = saved(false);
    let startup = prepare(&base);
    let project = |code: &str| {
        let mut doc = base.clone();
        add(&mut doc, 2, code);
        doc
    };
    let direct = project(DELAY);
    let xml = direct.project().unwrap().checked_save_xml().unwrap();
    let plan = direct.to_realtime_engine_plan().unwrap();
    let explicit = project("aout1 delay ain1 * 1, .005\naout2 delay ain2 * 1.0, .005");
    let live = direct.live_mixer_routing_update(&startup).unwrap();
    // Both branches allocate a distinct entry, even on document clones.
    // Compare the complete program after accounting for that one identity.
    let mut expected = explicit
        .live_mixer_routing_update(&startup)
        .unwrap()
        .effect()
        .clone();
    let direct_key = &live.effect().processors[1].key;
    assert_ne!(expected.processors[1].key, *direct_key);
    expected.processors[1].key.clone_from(direct_key);
    assert_eq!(live.effect(), &expected);
    assert!(live.effect().processors[1].stateful.is_some());
    assert_eq!(live.effect(), prepare(&direct).initial());
    assert!(plan.playback.csd_text.contains("delay ain1, .005"));
    assert_eq!(direct.project().unwrap().checked_save_xml().unwrap(), xml);
    assert_eq!(
        load(&xml, "reopened")
            .to_realtime_engine_plan()
            .unwrap()
            .playback
            .csd_text,
        plan.playback.csd_text
    );
    for code in [
        DELAY.replace("ain1", "ain2"),
        DELAY.replace("ain1", "ain1 *"),
        DELAY.replace("ain2", "ain2 * 0.5 * 1"),
        DELAY.replace(".005", ".0001"),
        DELAY.replace(".005", "1.01"),
        DELAY.replace(".005", "NaN"),
        format!("{DELAY}\naout2 = ain1"),
    ] {
        assert!(
            project(&code).live_mixer_routing_update(&startup).is_err(),
            "{code}"
        );
    }
}

#[test]
fn only_the_subchannel_entries_retire_and_restore_at_their_original_sites() {
    for survivor in [false, true] {
        let (mut doc, startup, mut owners) = installed(survivor);
        let saved = doc.history_state();
        let original = doc.mixer_snapshot();
        let room = &original.channels[2];
        let full = owners.cold_placements().to_vec();
        assert_eq!(full[0], (room.pre[0].id.clone(), 4, 0));
        assert_eq!(full[1], (room.pre[1].id.clone(), 4, 0));
        let mut redo = None;
        let mut lifetime = startup.graph.strips[2].incarnation;
        for _ in 0..2 {
            let mut stale = doc.live_mixer_routing_update(&startup).unwrap();
            let removal = match redo.take() {
                None => mix(
                    &mut doc,
                    MixerEdit::RemoveSubchannel {
                        target: room.id.clone(),
                    },
                ),
                Some(inverse) => doc.replay(&inverse).unwrap(),
            };
            assert_ne!(doc.history_state(), saved);
            let (small, gone) = resolve(&doc, &startup, &owners);
            assert_eq!(gone.retired_ordered_strip().unwrap().incarnation, lifetime);
            assert!(gone.supports_cold_placements());
            assert_eq!(gone.cold_placements(), &full[2..]);
            assert_eq!(gone.controls(), owners.controls());
            assert_eq!(small.strips.last(), startup.graph.strips.last());
            assert_eq!(small.sends.len(), 2);
            for (send, prior) in small.sends.iter().zip(&startup.graph.sends) {
                assert_eq!(prior.amount, 0.5);
                let mut expected = *prior;
                expected.destination = 3;
                assert_eq!(*send, expected);
            }
            assert!(stale.resolve_dynamic(&gone, 256, 1024).is_err());
            let xml = doc.project().unwrap().checked_save_xml().unwrap();
            assert_eq!(
                doc.to_disk_csd().unwrap(),
                load(&xml, "deleted").to_disk_csd().unwrap()
            );
            redo = Some(doc.replay(&removal.inverse).unwrap().inverse);
            assert_eq!(doc.history_state(), saved);
            assert_eq!(doc.mixer_snapshot(), original);
            let (restored, active) = resolve(&doc, &startup, &gone);
            assert!(active.retired_ordered_strip().is_none());
            assert_eq!(active.cold_placements(), full);
            assert_eq!(restored.sends, startup.graph.sends);
            assert!(restored.strips[2].incarnation > lifetime);
            lifetime = restored.strips[2].incarnation;
            owners = active;
        }
        mix(
            &mut doc,
            MixerEdit::SetEntryEnabled {
                target: room.pre[0].id.clone(),
                enabled: true,
            },
        );
        let (_, enabled) = resolve(&doc, &startup, &owners);
        assert_eq!(enabled.cold_placements(), full);
    }
}

#[test]
fn an_unrelated_live_subchannel_keeps_its_level_owner_through_removal_and_undo() {
    let (mut doc, startup, owners) = installed(true);
    mix(&mut doc, MixerEdit::AddSubchannel {});
    let (full, added) = resolve(&doc, &startup, &owners);
    let [_, _, room, other, _] = doc.mixer_snapshot().channels.try_into().unwrap();
    assert_eq!(full.sends.len(), 2);
    assert_eq!(added.controls().len(), 3);
    assert!(added.controls().iter().any(|control| {
        control.owner == other.id && control.kind == blue_data::project::DynamicMixerKind::Level
    }));

    let removal = mix(&mut doc, MixerEdit::RemoveSubchannel { target: room.id });
    let (small, gone) = resolve(&doc, &startup, &added);
    assert_eq!(gone.controls(), added.controls());
    assert_eq!(small.strips[2], full.strips[3]);
    assert_eq!(gone.cold_placements(), &added.cold_placements()[2..]);

    doc.replay(&removal.inverse).unwrap();
    let (restored, active) = resolve(&doc, &startup, &gone);
    assert_eq!(active.controls(), added.controls());
    assert_eq!(restored.strips[3], full.strips[3]);
    assert!(restored.strips[2].incarnation > full.strips[2].incarnation);
    assert_eq!(restored.sends, full.sends);
    assert_eq!(active.cold_placements(), added.cold_placements());
}

fn reject(
    doc: &ProjectDocument,
    startup: &LiveMixerRoutingStartup,
    owners: &LiveMixerRoutingOwners,
) {
    let mut candidate = doc.live_mixer_routing_update(startup).unwrap();
    let graph = candidate.graph().clone();
    assert!(candidate.resolve_dynamic(owners, 256, 1024).is_err());
    assert_eq!(candidate.graph(), &graph);
    assert!(!candidate.dynamic_routes_resolved());
}

#[test]
fn a_different_rack_or_input_cannot_borrow_the_inverse() {
    let (mut doc, startup, owners) = installed(true);
    let [first, _, room, master] = doc.mixer_snapshot().channels.try_into().unwrap();
    let gain = &room.pre[0].id;
    let delay = &room.pre[1].id;
    let removal = mix(
        &mut doc,
        MixerEdit::RemoveSubchannel {
            target: room.id.clone(),
        },
    );
    let (_, gone) = resolve(&doc, &startup, &owners);
    for edit in [
        MixerEdit::SetEntryEnabled {
            target: master.pre[0].id.clone(),
            enabled: false,
        },
        MixerEdit::SetChannelLevel {
            target: first.id.clone(),
            level: -3.,
        },
        MixerEdit::SetSendAmount {
            target: first.post[0].id.clone(),
            amount: 0.4,
        },
    ] {
        let mut changed = doc.clone();
        mix(&mut changed, edit);
        reject(&changed, &startup, &owners);
    }
    doc.replay(&removal.inverse).unwrap();
    for edit in [
        MixerEdit::SetEntryEnabled {
            target: gain.clone(),
            enabled: true,
        },
        MixerEdit::SetEntryEnabled {
            target: delay.clone(),
            enabled: false,
        },
        MixerEdit::MoveEntry {
            target: delay.clone(),
            tap: MixerTap::Pre,
            index: 0,
        },
        MixerEdit::MoveEntry {
            target: gain.clone(),
            tap: MixerTap::Post,
            index: 0,
        },
        MixerEdit::SetSendDestination {
            target: first.post[0].id.clone(),
            destination: master.id.clone(),
        },
        MixerEdit::SetChannelLevel {
            target: room.id.clone(),
            level: -3.,
        },
    ] {
        let mut changed = doc.clone();
        mix(&mut changed, edit);
        reject(&changed, &startup, &gone);
    }
    let mut impostor = doc.clone();
    mix(
        &mut impostor,
        MixerEdit::RemoveEntry {
            target: delay.clone(),
        },
    );
    add(&mut impostor, 2, DELAY);
    reject(&impostor, &startup, &gone);
    gates(&mut impostor, first.id.clone(), Some(true), None);
    let mut close = impostor.live_mixer_routing_gates(&startup).unwrap();
    let closed = close.resolve_dynamic(&gone, 256, 1024).unwrap();
    assert_eq!(closed.retired_ordered_strip(), gone.retired_ordered_strip());
    assert_eq!(closed.cold_placements(), gone.cold_placements());
    assert_eq!(close.graph().strips.len(), 3);
    gates(&mut impostor, first.id, Some(false), None);
    assert!(
        impostor
            .live_mixer_routing_gates(&startup)
            .unwrap()
            .resolve_dynamic(&closed, 256, 1024)
            .is_err()
    );
    let (_, active) = resolve(&doc, &startup, &gone);
    assert_eq!(active.cold_placements(), owners.cold_placements());
}

#[test]
fn active_automation_and_pinned_writers_do_not_gain_removal_authority() {
    let mut doc = saved(false);
    let startup = prepare(&doc);
    let [_, _, room, master] = doc.mixer_snapshot().channels.try_into().unwrap();
    let patch = doc.automation_patch(
        doc.automation_snapshot().layers[0].id.clone(),
        AutomationEdit::Assign {
            owner: master.id,
            id: "study-gain".into(),
            enable: true,
        },
    );
    doc.submit(ProjectOperation::Automation(patch))
        .unwrap()
        .unwrap();
    mix(&mut doc, MixerEdit::RemoveSubchannel { target: room.id });
    assert!(doc.live_mixer_routing_update(&startup).is_err());
    let writer = "ga_bluesub_Room_0 += aTone\n";
    let xml = saved(false)
        .project()
        .unwrap()
        .checked_save_xml()
        .unwrap()
        .replacen("blueMixerOut", &format!("{writer}blueMixerOut"), 1);
    let mut doc = load(&xml, "pinned");
    let startup = prepare(&doc);
    // Removing the authored writer permits the document edit, but the
    // compiled voice still writes to Room until playback restarts.
    let voice = doc.instrument_targets().remove(0);
    let patch = doc.patch(
        None,
        ProjectEdit {
            instrument: Some(InstrumentEdit {
                target: voice.id,
                text: voice.text.unwrap().replace(writer, ""),
                ..Default::default()
            }),
            ..Default::default()
        },
    );
    doc.submit(ProjectOperation::Text(patch)).unwrap().unwrap();
    let target = doc.mixer_snapshot().channels[2].id.clone();
    mix(&mut doc, MixerEdit::RemoveSubchannel { target });
    assert!(doc.live_mixer_routing_update(&startup).is_err());
}

#[test]
fn a_saved_subchannel_rack_with_an_outgoing_send_cannot_retire() {
    let mut doc = saved(false);
    let [_, _, room, master] = doc.mixer_snapshot().channels.try_into().unwrap();
    mix(
        &mut doc,
        MixerEdit::AddSend {
            channel: room.id.clone(),
            tap: MixerTap::Post,
            destination: master.id,
        },
    );
    let startup = prepare(&doc);
    let owners = startup.dynamic_owners().unwrap();
    assert_eq!(startup.graph.chains[5].len(), 1);
    assert_eq!(owners.cold_placements()[0].0, room.pre[0].id);
    let removal = mix(&mut doc, MixerEdit::RemoveSubchannel { target: room.id });
    reject(&doc, &startup, &owners);
    doc.replay(&removal.inverse).unwrap();
    let (restored, active) = resolve(&doc, &startup, &owners);
    assert_eq!(restored.sends, startup.graph.sends);
    assert!(active.retired_ordered_strip().is_none());
}

#[test]
fn an_undelivered_undo_cannot_move_a_retired_delay_to_master() {
    let (mut doc, startup, owners) = installed(false);
    let [_, _, room, master] = doc.mixer_snapshot().channels.try_into().unwrap();
    let delay = room.pre[1].id.clone();
    let removal = mix(
        &mut doc,
        MixerEdit::RemoveSubchannel {
            target: room.id.clone(),
        },
    );
    let (_, gone) = resolve(&doc, &startup, &owners);
    assert!(gone.cold_placements().is_empty());

    // The same definition under a new key is a legitimate insertion.
    let mut independent = doc.clone();
    add(&mut independent, 2, DELAY);
    let (_, fresh) = resolve(&independent, &startup, &gone);
    assert_ne!(fresh.cold_placements()[0].0, delay);

    // Coalesce all three document edits before presenting the next image.
    doc.replay(&removal.inverse).unwrap();
    mix(
        &mut doc,
        MixerEdit::MoveEntryTo {
            target: delay.clone(),
            channel: master.id,
            tap: MixerTap::Pre,
            index: 0,
        },
    );
    mix(&mut doc, MixerEdit::RemoveSubchannel { target: room.id });
    assert_eq!(doc.mixer_snapshot().channels[2].pre[0].id, delay);
    reject(&doc, &startup, &gone);
}
