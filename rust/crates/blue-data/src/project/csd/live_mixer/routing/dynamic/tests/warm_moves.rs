use super::*;
use crate::project::EffectEdit;

const DELAYS: &str = include_str!("../../../../../../../../../fixtures/live-delay.blue");

fn one_delay() -> ProjectDocument {
    let mut xml = DELAYS.to_owned();
    let after = xml.find("</effect>").unwrap() + "</effect>".len();
    xml.replace_range(after..xml.find("</effectsChain>").unwrap(), "");
    load(&xml)
}

fn place(
    doc: &mut ProjectDocument,
    key: &str,
    channel: &str,
    tap: MixerTap,
    index: usize,
) -> ProjectChange {
    edit(
        doc,
        MixerEdit::MoveEntryTo {
            target: key.into(),
            channel: channel.into(),
            tap,
            index,
        },
    )
}

#[test]
fn one_initialization_and_one_guarded_dispatch_per_tap() {
    let doc = one_delay();
    let pass = startup(&doc);
    let csd = &pass.csd_text;
    assert_eq!(csd.matches("blueWarm0:Opcode = create(").count(), 1);
    assert_eq!(csd.matches("init blueWarm0,").count(), 1);
    for bus in ["ga_bluemix_0", "ga_bluesub_Master", "aBlueReturn"] {
        assert_eq!(
            csd.matches(&format!("perf blueWarm0, {bus}_0, {bus}_1"))
                .count(),
            2
        );
    }
    assert_eq!(csd.matches("kBlueWarmCount == 0 then").count(), 5);
    assert!(csd.contains("kMixCount blueMixerCount 3"));
    assert!(csd.contains("kMixColdStatus perf blueMixerColdInstr0"));
    assert!(csd.contains("aMixGain blueMixerGain kBlueMode"));
    assert!(!doc.to_disk_csd().unwrap().contains("blueWarm"));
    assert!(
        !doc.to_realtime_engine_plan()
            .unwrap()
            .playback
            .csd_text
            .contains("blueWarm")
    );
    let full = startup(&load(DELAYS));
    assert!(full.dynamic_owners().unwrap().warm_placement().is_none());
    assert!(!full.csd_text.contains("kBlueWarmCount"));
    assert!(
        startup(&load(STUDY))
            .dynamic_owners()
            .unwrap()
            .warm_placement()
            .is_none()
    );
}

#[test]
fn sparse_return_and_disabled_send_preserve_one_warm_owner_across_history() {
    let mut doc = one_delay();
    let pass = startup(&doc);
    let initial = pass.dynamic_owners().unwrap();
    let key = &pass.initial().processors[0].key;
    let [source, master] = doc.mixer_snapshot().channels.try_into().unwrap();
    assert_eq!(initial.warm_placement(), Some((3, 0)));
    edit(&mut doc, MixerEdit::AddSubchannel {});
    let room = bus(&doc, 0);
    edit(
        &mut doc,
        MixerEdit::AddSend {
            channel: source.id.clone(),
            tap: MixerTap::Pre,
            destination: room.clone(),
        },
    );
    let send = doc.mixer_snapshot().channels[0].pre[0].clone();
    if send.enabled {
        edit(
            &mut doc,
            MixerEdit::SetEntryEnabled {
                target: send.id.clone(),
                enabled: false,
            },
        );
    }
    let (graph, base) = resolve(&doc, &pass, &initial);
    assert!(!graph.sends[0].enabled);
    assert_eq!(base.warm_placement(), Some((3, 0)));
    place(&mut doc, key, &source.id, MixerTap::Pre, 0);
    let mut candidate = doc.live_mixer_routing_update(&pass).unwrap();
    assert!(!candidate.retain_unavailable_effects(pass.initial().processors.iter()));
    assert!(!candidate.retain_effect());
    assert_eq!(candidate.effect(), pass.initial());
    let before = candidate.resolve_dynamic(&base, 256, 1024).unwrap();
    assert_eq!(candidate.graph(), &graph);
    assert!(!before.same_switches(&base));
    assert_eq!(before.warm_placement(), Some((0, 0)));
    let change = place(&mut doc, key, &source.id, MixerTap::Pre, 2);
    // A rejected move must never be smuggled in by a later mute.
    assert!(
        doc.live_mixer_routing_gates(&pass)
            .unwrap()
            .resolve_dynamic(&before, 256, 1024)
            .is_err()
    );
    let (across, after) = resolve(&doc, &pass, &before);
    assert_eq!(across, graph);
    assert_eq!(after.warm_placement(), Some((0, 1)));
    assert!(!after.same_switches(&before));
    assert_eq!(target(&after, &send.id), target(&before, &send.id));
    let gates = doc
        .live_mixer_routing_gates(&pass)
        .unwrap()
        .resolve_dynamic(&after, 256, 1024)
        .unwrap();
    assert_eq!(gates.warm_placement(), after.warm_placement());
    let redo = doc.replay(&change.inverse).unwrap();
    let (_, undone) = resolve(&doc, &pass, &gates);
    assert!(undone.same_switches(&before));
    doc.replay(&redo.inverse).unwrap();
    let (_, mut active) = resolve(&doc, &pass, &undone);
    assert!(active.same_switches(&after));
    for (strip, tap, site) in [
        (&room, MixerTap::Post, 5),
        (&room, MixerTap::Pre, 4),
        (&source.id, MixerTap::Post, 1),
        (&master.id, MixerTap::Pre, 2),
        (&master.id, MixerTap::Post, 3),
    ] {
        place(&mut doc, key, strip, tap, 0);
        let (next, owners) = resolve(&doc, &pass, &active);
        assert_eq!(next, graph);
        assert_eq!(owners.warm_placement(), Some((site, 0)));
        active = owners;
    }
}

#[test]
fn removal_cannot_silently_evict_a_return_resident_or_publish_a_refused_move() {
    let mut doc = one_delay();
    let pass = startup(&doc);
    let initial = pass.dynamic_owners().unwrap();
    let key = &pass.initial().processors[0].key;
    let master = doc.mixer_snapshot().channels[1].id.clone();
    edit(&mut doc, MixerEdit::AddSubchannel {});
    let room = bus(&doc, 0);
    place(&mut doc, key, &room, MixerTap::Post, 0);
    let (_, resident) = resolve(&doc, &pass, &initial);
    place(&mut doc, key, &master, MixerTap::Post, 0);
    let (_, returned) = resolve(&doc, &pass, &resident);
    edit(&mut doc, MixerEdit::RemoveSubchannel { target: room });
    let mut candidate = doc.live_mixer_routing_update(&pass).unwrap();
    assert!(candidate.resolve_dynamic(&resident, 256, 1024).is_err());
    assert_eq!(
        candidate
            .resolve_dynamic(&returned, 256, 1024)
            .unwrap()
            .warm_placement(),
        Some((3, 0))
    );
}

#[test]
fn warm_projection_rejects_changed_definition_competing_owner_and_identical_replacement() {
    let mut doc = one_delay();
    let pass = startup(&doc);
    let key = &pass.initial().processors[0].key;
    let source = doc.mixer_snapshot().channels[0].id.clone();
    place(&mut doc, key, &source, MixerTap::Pre, 0);
    let code = DELAYS
        .split_once("<code>")
        .unwrap()
        .1
        .split_once("</code>")
        .unwrap()
        .0;
    for operation in [
        MixerEdit::EditEffect {
            target: key.clone(),
            edits: vec![EffectEdit::Definition {
                name: "Delay".into(),
                inputs: 2,
                outputs: 2,
                modern: true,
                code: code.replace("0.04", "0.08"),
                comments: String::new(),
            }],
        },
        MixerEdit::DuplicateEffect {
            target: key.clone(),
        },
    ] {
        let change = edit(&mut doc, operation);
        assert!(doc.live_mixer_routing_update(&pass).is_err());
        assert!(
            doc.live_mixer_routing_gates(&pass)
                .unwrap()
                .resolve_dynamic(&pass.dynamic_owners().unwrap(), 256, 1024)
                .is_err()
        );
        doc.replay(&change.inverse).unwrap();
        assert!(doc.live_mixer_routing_update(&pass).is_ok());
    }
    edit(
        &mut doc,
        MixerEdit::DuplicateEffect {
            target: key.clone(),
        },
    );
    edit(
        &mut doc,
        MixerEdit::RemoveEntry {
            target: key.clone(),
        },
    );
    assert!(doc.live_mixer_routing_update(&pass).is_err());
}

#[test]
fn ordinary_master_rack_survives_bypass_reordering_insertion_retirement_and_undo() {
    let mut doc = one_delay();
    let pass = startup(&doc);
    let key = &pass.initial().processors[0].key;
    let mut owners = pass.dynamic_owners().unwrap();
    let mut check = |doc: &ProjectDocument| {
        let mut candidate = doc.live_mixer_routing_update(&pass).unwrap();
        assert_eq!(candidate.effect(), &doc.live_master_rack().unwrap());
        assert!(!candidate.retain_effect());
        owners = candidate.resolve_dynamic(&owners, 256, 1024).unwrap();
        assert_eq!(owners.warm_placement(), Some((pass.post_site, 0)));
    };
    for operation in [
        MixerEdit::SetEntryEnabled {
            target: key.clone(),
            enabled: false,
        },
        MixerEdit::SetEntryEnabled {
            target: key.clone(),
            enabled: true,
        },
        MixerEdit::DuplicateEffect {
            target: key.clone(),
        },
        MixerEdit::MoveEntry {
            target: key.clone(),
            tap: MixerTap::Post,
            index: 2,
        },
        MixerEdit::RemoveEntry {
            target: key.clone(),
        },
    ] {
        let change = edit(&mut doc, operation);
        check(&doc);
        let redo = doc.replay(&change.inverse).unwrap();
        check(&doc);
        doc.replay(&redo.inverse).unwrap();
        check(&doc);
    }
}

#[test]
fn assignment_changes_allow_master_mute_and_undo_only_at_the_confirmed_delay_site() {
    for moved in [false, true] {
        let mut doc = one_delay();
        let pass = startup(&doc);
        let key = &pass.initial().processors[0].key;
        let [source, master] = doc.mixer_snapshot().channels.try_into().unwrap();
        let mut owners = pass.dynamic_owners().unwrap();
        if moved {
            place(&mut doc, key, &source.id, MixerTap::Pre, 0);
            owners = resolve(&doc, &pass, &owners).1;
        }
        let patch = doc.arrangement_patch(crate::project::ArrangementEdit::SetEnabled {
            target: doc.instrument_targets()[0].id.clone(),
            enabled: false,
        });
        doc.submit(ProjectOperation::Arrangement(patch))
            .unwrap()
            .unwrap();
        assert!(doc.live_mixer_routing_update(&pass).is_err());
        let mute = edit(
            &mut doc,
            MixerEdit::SetChannelGates {
                target: master.id,
                muted: Some(true),
                solo: None,
            },
        );
        let mut closing = doc.live_mixer_routing_gates(&pass).unwrap();
        let closed = closing.resolve_dynamic(&owners, 256, 1024).unwrap();
        assert_eq!(closing.graph().strips.last().unwrap().gate, 0.);
        doc.replay(&mute.inverse).unwrap();
        let mut opening = doc.live_mixer_routing_gates(&pass).unwrap();
        let opened = opening.resolve_dynamic(&closed, 256, 1024).unwrap();
        assert_eq!(opening.graph().strips.last().unwrap().gate, 1.);
        assert_eq!(opened.warm_placement(), owners.warm_placement());
        assert!(opening.retain_effect());
        assert!(doc.live_mixer_routing_update(&pass).is_err());

        place(&mut doc, key, &source.id, MixerTap::Post, 0);
        assert!(
            doc.live_mixer_routing_gates(&pass)
                .unwrap()
                .resolve_dynamic(&closed, 256, 1024)
                .is_err()
        );
    }
}

#[test]
fn pending_transfer_only_allows_a_strictly_tighter_gate_on_the_installed_path() {
    let mut doc = one_delay();
    let pass = startup(&doc);
    let initial = pass.dynamic_owners().unwrap();
    let source = doc.mixer_snapshot().channels[0].id.clone();
    place(
        &mut doc,
        &pass.initial().processors[0].key,
        &source,
        MixerTap::Pre,
        0,
    );
    let mute = edit(
        &mut doc,
        MixerEdit::SetChannelGates {
            target: source,
            muted: Some(true),
            solo: None,
        },
    );
    let mut gates = doc.live_mixer_routing_gates(&pass).unwrap();
    let tighter = gates.resolve_dynamic(&initial, 256, 1024).unwrap();
    assert_eq!(tighter.warm_placement(), initial.warm_placement());
    assert_eq!(gates.graph().strips[0].gate, 0.);
    doc.replay(&mute.inverse).unwrap();
    assert!(
        doc.live_mixer_routing_gates(&pass)
            .unwrap()
            .resolve_dynamic(&tighter, 256, 1024)
            .is_err()
    );
}

#[test]
fn an_unqualified_warm_rack_can_only_close_gates_on_the_last_confirmed_graph() {
    for moved in [false, true] {
        let mut doc = one_delay();
        let pass = startup(&doc);
        let key = &pass.initial().processors[0].key;
        let [source, master] = doc.mixer_snapshot().channels.try_into().unwrap();
        let mut owners = pass.dynamic_owners().unwrap();
        if moved {
            place(&mut doc, key, &source.id, MixerTap::Pre, 0);
            owners = resolve(&doc, &pass, &owners).1;
        }
        let mut operations = vec![
            MixerEdit::EditEffect {
                target: key.clone(),
                edits: vec![EffectEdit::Definition {
                    name: "Delay".into(),
                    inputs: 2,
                    outputs: 2,
                    modern: true,
                    code: "aout1 = ain1 * 0.5\naout2 = ain2 * 0.25".into(),
                    comments: String::new(),
                }],
            },
            MixerEdit::AddEffect {
                channel: source.id.clone(),
                tap: MixerTap::Post,
                edits: vec![],
            },
        ];
        if moved {
            operations.push(MixerEdit::RemoveEntry {
                target: key.clone(),
            });
        }
        for operation in operations {
            let removal = matches!(operation, MixerEdit::RemoveEntry { .. });
            let invalid = edit(&mut doc, operation);
            let full = doc.live_mixer_routing_update(&pass);
            if removal {
                // A missing owner proposes an empty home rack. Only the
                // host knows that its last receipt was a transferred token,
                // and rejects retiring that owner away from Master Post.
                assert!(full.unwrap().effect().processors.is_empty());
            } else {
                assert!(full.is_err());
            }
            let gates = |doc: &ProjectDocument| doc.live_mixer_routing_gates(&pass).unwrap();
            assert!(gates(&doc).resolve_dynamic(&owners, 256, 1024).is_err());
            let muted = edit(
                &mut doc,
                MixerEdit::SetChannelGates {
                    target: master.id.clone(),
                    muted: Some(true),
                    solo: None,
                },
            );
            let mut closing = gates(&doc);
            let closed = closing.resolve_dynamic(&owners, 256, 1024).unwrap();
            assert_eq!(closed.warm_placement(), owners.warm_placement());
            assert_eq!(closing.graph().strips.last().unwrap().gate, 0.);
            assert!(closing.retain_effect());
            assert!(gates(&doc).resolve_dynamic(&closed, 256, 1024).is_err());
            doc.replay(&muted.inverse).unwrap();
            assert!(gates(&doc).resolve_dynamic(&closed, 256, 1024).is_err());
            doc.replay(&invalid.inverse).unwrap();
            assert!(gates(&doc).resolve_dynamic(&closed, 256, 1024).is_ok());
        }
    }
}

#[test]
fn transferred_bypass_only_changes_the_switch_across_undo_and_redo() {
    let mut doc = one_delay();
    let pass = startup(&doc);
    assert!(pass.csd_text.contains("kBlueMode == 1"));
    assert!(pass.csd_text.contains("elseif kBlueToken != -1 then"));
    let key = &pass.initial().processors[0].key;
    let source = doc.mixer_snapshot().channels[0].id.clone();
    place(&mut doc, key, &source, MixerTap::Pre, 0);
    let (graph, mut owners) = resolve(&doc, &pass, &pass.dynamic_owners().unwrap());
    let mut change = edit(
        &mut doc,
        MixerEdit::SetEntryEnabled {
            target: key.clone(),
            enabled: false,
        },
    );
    for enabled in [false, true, false] {
        let mut proposal = doc.live_mixer_routing_update(&pass).unwrap();
        assert!(!proposal.retain_effect());
        let processor = &proposal.effect().processors[0];
        assert!(processor.matches_owner(&pass.initial().processors[0]));
        assert_eq!(processor.enabled, enabled);
        owners = proposal.resolve_dynamic(&owners, 256, 1024).unwrap();
        assert_eq!(owners.warm_placement(), Some((0, 0)));
        assert_eq!(proposal.graph(), &graph);
        change = doc.replay(&change.inverse).unwrap();
    }
}
