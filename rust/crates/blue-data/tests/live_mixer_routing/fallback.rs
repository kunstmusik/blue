use super::*;

fn parallel() -> String {
    fixture().replace("<mixer>", r#"<mixer panningEnabled="false">"#)
        .replacen("<outChannel>Master", "<outChannel>Warm Return", 1)
        .replacen(r#"<effectsChain bin="post"/>"#,
            r#"<effectsChain bin="post"><send><sendChannel>Warm Return</sendChannel><level>0.25</level><enabled>true</enabled></send></effectsChain>"#, 1)
}

fn remove(doc: &mut ProjectDocument) -> ProjectChange {
    let target = doc.mixer_snapshot().channels[1].id.clone();
    mix(doc, MixerEdit::RemoveSubchannel { target })
}

#[test]
fn one_removal_redirects_both_edges_once_and_undo_restores_only_the_original_keys() {
    let mut doc = load(&parallel(), "fallback");
    let saved = doc.mixer_snapshot();
    let plan = doc.to_realtime_engine_plan().unwrap();
    let startup = doc.prepare_live_mixer_routing(&plan).unwrap();
    let before = startup.live_state(&plan, &doc).unwrap();
    let mut parked = startup.graph.clone();
    assert_eq!(parked.strips[0].output, 1);
    assert_eq!(parked.sends[0].destination, 1);
    parked.strips[0].output = 2;
    parked.sends[0].destination = 2;

    let removed = remove(&mut doc);
    let current = startup.installed_controls(&plan, &doc).unwrap();
    assert!(before.update_to(&current).unwrap().deferred.is_none());
    for _ in 0..2 {
        assert_eq!(doc.live_mixer_routing_candidate(&startup).unwrap(), parked);
        let mut proposal = doc.live_mixer_routing_update(&startup).unwrap();
        assert!(proposal.master_fallback());
        for _ in 0..2 {
            proposal
                .resolve_retained_routes(&startup.graph, startup.strip_mutes())
                .unwrap();
            assert_eq!(proposal.graph(), &parked);
        }
        let mut changed = startup.graph.clone();
        changed.sends[0].destination = 2;
        assert!(
            proposal
                .resolve_retained_routes(&changed, startup.strip_mutes())
                .is_err()
        );
        assert_eq!(proposal.graph(), &parked);
    }

    let add = mix(&mut doc, MixerEdit::AddSubchannel {});
    let replacement = doc.mixer_snapshot().channels[1].id.clone();
    assert_ne!(replacement, saved.channels[1].id);
    let rename = mix(
        &mut doc,
        MixerEdit::RenameSubchannel {
            target: replacement.clone(),
            name: "Warm Return".into(),
        },
    );
    let route = mix(
        &mut doc,
        MixerEdit::SetOutput {
            target: saved.channels[0].id.clone(),
            destination: replacement,
        },
    );
    let mut held = doc.live_mixer_routing_update(&startup).unwrap();
    assert!(!held.master_fallback());
    held.resolve_retained_routes(&parked, startup.strip_mutes())
        .unwrap();
    assert_eq!(held.graph(), &parked);
    for change in [route, rename, add] {
        doc.replay(&change.inverse).unwrap();
        doc.live_mixer_routing_update(&startup).unwrap();
    }
    let redo = doc.replay(&removed.inverse).unwrap();
    assert_eq!(doc.mixer_snapshot(), saved);
    let mut restored = doc.live_mixer_routing_update(&startup).unwrap();
    assert!(!restored.master_fallback());
    restored
        .resolve_confirmed_routes(&parked, startup.strip_mutes(), true)
        .unwrap();
    assert_eq!(restored.graph(), &startup.graph);
    doc.replay(&redo.inverse).unwrap();
    let mut next = doc.live_mixer_routing_update(&startup).unwrap();
    assert!(next.master_fallback());
    next.resolve_retained_routes(&startup.graph, startup.strip_mutes())
        .unwrap();
    assert_eq!(next.graph(), &parked);
}

#[test]
fn removal_followups_keep_receipted_edges_and_apply_independent_amount_and_mute() {
    for accepted in [false, true] {
        let mut doc = load(&parallel(), "followup");
        let plan = doc.to_realtime_engine_plan().unwrap();
        let startup = doc.prepare_live_mixer_routing(&plan).unwrap();
        let channel = doc.mixer_snapshot().channels.remove(0);
        remove(&mut doc);
        let removal = doc.live_mixer_routing_update(&startup).unwrap();
        assert!(removal.master_fallback());
        let mut confirmed = if accepted {
            removal.graph()
        } else {
            &startup.graph
        }
        .clone();
        mix(
            &mut doc,
            MixerEdit::SetSendAmount {
                target: channel.post[0].id.clone(),
                amount: 0.375,
            },
        );
        let mut amount = doc.live_mixer_routing_update(&startup).unwrap();
        assert!(!amount.master_fallback());
        amount
            .resolve_retained_routes(&confirmed, startup.strip_mutes())
            .unwrap();
        confirmed.sends[0].amount = 0.375;
        assert_eq!(amount.graph(), &confirmed);
        gates(&mut doc, channel.id, Some(true), None);
        let mut mute = doc.live_mixer_routing_update(&startup).unwrap();
        mute.resolve_retained_routes(&confirmed, startup.strip_mutes())
            .unwrap();
        confirmed.strips[0].gate = 0.;
        confirmed.sends[0].gate = 0.;
        assert_eq!(mute.graph(), &confirmed);
    }
}

#[test]
fn refused_unmute_and_refused_route_cannot_open_a_path_through_removal() {
    for closed in 0..5 {
        let mut doc = load(&parallel(), "refused");
        let plan = doc.to_realtime_engine_plan().unwrap();
        let startup = doc.prepare_live_mixer_routing(&plan).unwrap();
        let channels = doc.mixer_snapshot().channels;
        let protect = |doc: &mut ProjectDocument| match closed {
            0..=2 => gates(doc, channels[closed].id.clone(), Some(true), None),
            3 => mix(
                doc,
                MixerEdit::SetEntryEnabled {
                    target: channels[0].post[0].id.clone(),
                    enabled: false,
                },
            ),
            _ => unreachable!(),
        };
        let change = if closed < 4 {
            protect(&mut doc)
        } else {
            mix(
                &mut doc,
                MixerEdit::SetOutput {
                    target: channels[0].id.clone(),
                    destination: channels[2].id.clone(),
                },
            )
        };
        let heard = doc.live_mixer_routing_update(&startup).unwrap();
        doc.replay(&change.inverse).unwrap();
        let refused = doc.live_mixer_routing_update(&startup).unwrap();
        assert_eq!(refused.graph(), &startup.graph);
        remove(&mut doc);
        let mut removal = doc.live_mixer_routing_update(&startup).unwrap();
        assert!(removal.master_fallback());
        assert!(
            removal
                .resolve_retained_routes(heard.graph(), heard.strip_mutes())
                .is_err()
        );
        mix(
            &mut doc,
            MixerEdit::SetSendAmount {
                target: channels[0].post[0].id.clone(),
                amount: 0.375,
            },
        );
        let mut later = doc.live_mixer_routing_update(&startup).unwrap();
        assert!(!later.master_fallback());
        later
            .resolve_retained_routes(heard.graph(), heard.strip_mutes())
            .unwrap();
        let mut expected = heard.graph().clone();
        expected.sends[0].amount = 0.375;
        assert_eq!(later.graph(), &expected);
        assert_eq!(later.strip_mutes(), heard.strip_mutes());
        // A deliberate close then Undo of that exact control may reopen it.
        if matches!(closed, 0 | 2 | 3) {
            let close = protect(&mut doc);
            let mut kept = doc.live_mixer_routing_update(&startup).unwrap();
            kept.resolve_retained_routes(&expected, heard.strip_mutes())
                .unwrap();
            assert_eq!(kept.graph(), &expected);
            doc.replay(&close.inverse).unwrap();
            for _ in 0..2 {
                let mut reopen = doc.live_mixer_routing_update(&startup).unwrap();
                assert!(reopen.protected_route_edit());
                reopen
                    .resolve_retained_routes(&expected, heard.strip_mutes())
                    .unwrap();
                let mut open = startup.graph.clone();
                open.sends[0].amount = 0.375;
                assert_eq!(reopen.graph(), &open);
                assert_eq!(reopen.strip_mutes(), startup.strip_mutes());
            }
        }
    }
}

#[test]
fn a_closed_or_partial_layout_keeps_both_destinations() {
    for xml in [
        parallel().replace(
            "<enabled>true</enabled></send>",
            "<enabled>false</enabled></send>",
        ),
        parallel().replace(
            "<level>-12</level>",
            "<level>-12</level><muted>true</muted>",
        ),
        parallel().replace("<level>-12</level>", "<level>-12</level><solo>true</solo>"),
    ] {
        let mut doc = load(&xml, "held");
        let plan = doc.to_realtime_engine_plan().unwrap();
        let startup = doc.prepare_live_mixer_routing(&plan).unwrap();
        let before = startup.live_state(&plan, &doc).unwrap();
        remove(&mut doc);
        let after = startup.installed_controls(&plan, &doc).unwrap();
        assert!(before.update_to(&after).unwrap().deferred.is_some());
        let mut held = doc.live_mixer_routing_update(&startup).unwrap();
        assert!(!held.master_fallback());
        held.resolve_retained_routes(&startup.graph, startup.strip_mutes())
            .unwrap();
        assert_eq!(held.graph().strips[0].output, 1);
        assert_eq!(held.graph().sends[0].destination, 1);
    }
}

#[test]
fn replacing_a_send_or_moving_it_to_a_different_source_cannot_authorize_removal() {
    for moved in [false, true] {
        let xml = parallel().replace(r#"<channelList list="channels">"#,
            r#"<channelList list="channels"><channel><name>Other</name><outChannel>Master</outChannel></channel>"#);
        let mut doc = load(&xml, "detached");
        let plan = doc.to_realtime_engine_plan().unwrap();
        let startup = doc.prepare_live_mixer_routing(&plan).unwrap();
        let channels = doc.mixer_snapshot().channels;
        let target = channels[1].post[0].id.clone();
        if moved {
            mix(
                &mut doc,
                MixerEdit::MoveSend {
                    target,
                    channel: channels[0].id.clone(),
                    tap: MixerTap::Post,
                },
            );
        } else {
            mix(&mut doc, MixerEdit::RemoveEntry { target });
            mix(
                &mut doc,
                MixerEdit::AddSend {
                    channel: channels[1].id.clone(),
                    tap: MixerTap::Post,
                    destination: channels[2].id.clone(),
                },
            );
        }
        doc.live_mixer_routing_update(&startup).unwrap();
        mix(
            &mut doc,
            MixerEdit::RemoveSubchannel {
                target: channels[2].id.clone(),
            },
        );
        let mut held = doc.live_mixer_routing_update(&startup).unwrap();
        assert!(!held.master_fallback());
        held.resolve_retained_routes(&startup.graph, startup.strip_mutes())
            .unwrap();
        assert_eq!(held.graph(), &startup.graph);
    }
}

#[test]
fn deleting_a_direct_writer_from_the_document_does_not_retire_the_compiled_writer() {
    use blue_data::project::{InstrumentEdit, ProjectEdit};
    let writer = "ga_bluesub_Warm_Return_0 += aTone\n";
    let xml = parallel().replace("blueMixerOut", &format!("{writer}blueMixerOut"));
    let mut doc = load(&xml, "writer");
    let plan = doc.to_realtime_engine_plan().unwrap();
    let startup = doc.prepare_live_mixer_routing(&plan).unwrap();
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
    doc.live_mixer_routing_update(&startup).unwrap();
    remove(&mut doc);
    let mut held = doc.live_mixer_routing_update(&startup).unwrap();
    assert!(!held.master_fallback());
    held.resolve_retained_routes(&startup.graph, startup.strip_mutes())
        .unwrap();
    assert_eq!(held.graph(), &startup.graph);
}

#[test]
fn stored_audio_post_code_excludes_live_removal_without_accessing_media() {
    let xml = parallel().replacen(
        "<score>",
        r#"<soundObjectLibrary>
        <soundObject type="blue.soundObject.AudioFile">
          <soundFileName>silent.wav</soundFileName>
          <csoundPostCode>ga_bluesub_Warm_Return_0 += aL</csoundPostCode>
        </soundObject>
        </soundObjectLibrary><score>"#,
        1,
    );
    let mut doc = load(&xml, "post");
    let plan = doc.to_realtime_engine_plan().unwrap();
    let startup = doc.prepare_live_mixer_routing(&plan).unwrap();
    remove(&mut doc);
    let mut held = doc.live_mixer_routing_update(&startup).unwrap();
    assert!(!held.master_fallback());
    held.resolve_retained_routes(&startup.graph, startup.strip_mutes())
        .unwrap();
    assert_eq!(held.graph(), &startup.graph);
}

#[test]
fn unmuting_a_soloed_source_can_reopen_master_after_fallback() {
    let mut doc = load(&parallel(), "solo-unmute");
    let plan = doc.to_realtime_engine_plan().unwrap();
    let startup = doc.prepare_live_mixer_routing(&plan).unwrap();
    let strip = source(&doc, 0);
    remove(&mut doc);
    let mut applied = doc.live_mixer_routing_update(&startup).unwrap();
    assert!(applied.master_fallback());
    applied
        .resolve_retained_routes(&startup.graph, startup.strip_mutes())
        .unwrap();
    for (muted, solo, level) in [
        (None, Some(true), 1.),
        (Some(true), None, 0.),
        (Some(false), None, 1.),
    ] {
        gates(&mut doc, strip.clone(), muted, solo);
        let mut change = doc.live_mixer_routing_update(&startup).unwrap();
        for _ in 0..2 {
            change
                .resolve_retained_routes(applied.graph(), applied.strip_mutes())
                .unwrap();
            let graph = change.graph();
            assert_eq!(graph.strips[0].output, 2);
            assert_eq!(graph.sends[0].destination, 2);
            assert_eq!(graph.strips[0].gate, level);
            assert_eq!(graph.sends[0].gate, level);
            assert_eq!(graph.strips[2].gate, level);
        }
        applied = change;
    }
}

#[test]
fn an_amount_cannot_retry_a_refused_pre_fader_move_after_failed_fallback() {
    let mut doc = load(
        &parallel().replacen("<level>0</level>", "<level>-9</level>", 1),
        "tap-refused",
    );
    let plan = doc.to_realtime_engine_plan().unwrap();
    let startup = doc.prepare_live_mixer_routing(&plan).unwrap();
    let target = doc.mixer_snapshot().channels[0].post[0].id.clone();
    let move_to = |tap| MixerEdit::MoveEntry {
        target: target.clone(),
        tap,
        index: 0,
    };
    mix(&mut doc, move_to(MixerTap::Pre));
    let refused = doc.live_mixer_routing_update(&startup).unwrap();
    assert_ne!(refused.graph().chains, startup.graph.chains);
    remove(&mut doc);
    let mut removal = doc.live_mixer_routing_update(&startup).unwrap();
    assert!(removal.master_fallback());
    assert!(
        removal
            .resolve_retained_routes(&startup.graph, startup.strip_mutes())
            .is_err()
    );
    mix(
        &mut doc,
        MixerEdit::SetSendAmount {
            target: target.clone(),
            amount: 0.375,
        },
    );
    let mut amount = doc.live_mixer_routing_update(&startup).unwrap();
    let mut heard = startup.graph.clone();
    heard.sends[0].amount = 0.375;
    for _ in 0..2 {
        amount
            .resolve_retained_routes(&startup.graph, startup.strip_mutes())
            .unwrap();
        assert_eq!(amount.graph(), &heard);
    }
    // A deliberate move can still change the tap without retrying removal.
    mix(&mut doc, move_to(MixerTap::Post));
    doc.live_mixer_routing_update(&startup).unwrap();
    mix(&mut doc, move_to(MixerTap::Pre));
    let mut moved = doc.live_mixer_routing_update(&startup).unwrap();
    assert!(moved.protected_route_edit());
    moved
        .resolve_retained_routes(&heard, startup.strip_mutes())
        .unwrap();
    heard.chains = refused.graph().chains.clone();
    assert_eq!(moved.graph(), &heard);
}

#[test]
fn a_send_disabled_at_startup_cannot_open_after_its_enable_was_refused() {
    let xml = parallel().replace(
        "<level>0.25</level><enabled>true",
        "<level>0.25</level><enabled>false",
    );
    let mut doc = load(&xml, "closed-at-start");
    let plan = doc.to_realtime_engine_plan().unwrap();
    let startup = doc.prepare_live_mixer_routing(&plan).unwrap();
    assert!(!startup.graph.sends[0].enabled);
    let target = doc.mixer_snapshot().channels[0].post[0].id.clone();
    mix(
        &mut doc,
        MixerEdit::SetEntryEnabled {
            target: target.clone(),
            enabled: true,
        },
    );
    let enabled = doc.live_mixer_routing_update(&startup).unwrap();
    assert!(enabled.graph().sends[0].enabled);
    remove(&mut doc);
    let mut removal = doc.live_mixer_routing_update(&startup).unwrap();
    assert!(removal.master_fallback());
    assert!(
        removal
            .resolve_retained_routes(&startup.graph, startup.strip_mutes())
            .is_err()
    );
    mix(
        &mut doc,
        MixerEdit::SetSendAmount {
            target,
            amount: 0.375,
        },
    );
    let mut later = doc.live_mixer_routing_update(&startup).unwrap();
    later
        .resolve_retained_routes(&startup.graph, startup.strip_mutes())
        .unwrap();
    let mut expected = startup.graph.clone();
    expected.sends[0].amount = 0.375;
    assert_eq!(later.graph(), &expected);
}

#[test]
fn undoing_a_refused_removal_does_not_retry_a_declined_unmute() {
    let mut doc = load(&parallel(), "refused-restore");
    let plan = doc.to_realtime_engine_plan().unwrap();
    let startup = doc.prepare_live_mixer_routing(&plan).unwrap();
    let source = doc.mixer_snapshot().channels[0].clone();
    let mute = gates(&mut doc, source.id.clone(), Some(true), None);
    let heard = doc.live_mixer_routing_update(&startup).unwrap();
    doc.replay(&mute.inverse).unwrap();
    let refused = doc.live_mixer_routing_update(&startup).unwrap();
    assert_eq!(refused.graph(), &startup.graph);
    let removed = remove(&mut doc);
    let mut proposal = doc.live_mixer_routing_update(&startup).unwrap();
    assert!(
        proposal
            .resolve_retained_routes(heard.graph(), heard.strip_mutes())
            .is_err()
    );
    doc.replay(&removed.inverse).unwrap();
    let mut restored = doc.live_mixer_routing_update(&startup).unwrap();
    assert!(!restored.parked_return());
    for _ in 0..2 {
        restored
            .resolve_retained_routes(heard.graph(), heard.strip_mutes())
            .unwrap();
        assert_eq!(restored.strip_mutes(), heard.strip_mutes());
        assert_eq!(restored.graph(), heard.graph());
    }
    mix(
        &mut doc,
        MixerEdit::SetSendAmount {
            target: source.post[0].id.clone(),
            amount: 0.375,
        },
    );
    let mut later = doc.live_mixer_routing_update(&startup).unwrap();
    later
        .resolve_retained_routes(restored.graph(), restored.strip_mutes())
        .unwrap();
    let mut expected = heard.graph().clone();
    expected.sends[0].amount = 0.375;
    assert_eq!(later.graph(), &expected);
    mix(&mut doc, MixerEdit::AddSubchannel {});
    let mut added = doc.live_mixer_routing_update(&startup).unwrap();
    added
        .resolve_retained_routes(later.graph(), later.strip_mutes())
        .unwrap();
    assert_eq!(added.graph(), &expected);
}

#[test]
fn undo_atomic_mute_and_solo_reopens_the_whole_confirmed_path() {
    let mut doc = load(&parallel(), "atomic-gates");
    let plan = doc.to_realtime_engine_plan().unwrap();
    let startup = doc.prepare_live_mixer_routing(&plan).unwrap();
    remove(&mut doc);
    let mut parked = doc.live_mixer_routing_update(&startup).unwrap();
    parked
        .resolve_retained_routes(&startup.graph, startup.strip_mutes())
        .unwrap();
    let source = doc.mixer_snapshot().channels[0].id.clone();
    let close = gates(&mut doc, source, Some(true), Some(true));
    let mut closed = doc.live_mixer_routing_update(&startup).unwrap();
    closed
        .resolve_retained_routes(parked.graph(), parked.strip_mutes())
        .unwrap();
    assert_eq!(closed.graph().strips[2].gate, 0.);
    doc.replay(&close.inverse).unwrap();
    let mut opened = doc.live_mixer_routing_update(&startup).unwrap();
    opened
        .resolve_retained_routes(closed.graph(), closed.strip_mutes())
        .unwrap();
    assert_eq!(opened.graph(), parked.graph());
}

#[test]
fn undo_of_a_declined_removal_does_not_retry_a_refused_destination() {
    for send in [false, true] {
        let mut doc = load(&parallel(), "declined-destination");
        let plan = doc.to_realtime_engine_plan().unwrap();
        let startup = doc.prepare_live_mixer_routing(&plan).unwrap();
        let channels = doc.mixer_snapshot().channels;
        let route = |destination: String| {
            if send {
                MixerEdit::SetSendDestination {
                    target: channels[0].post[0].id.clone(),
                    destination,
                }
            } else {
                MixerEdit::SetOutput {
                    target: channels[0].id.clone(),
                    destination,
                }
            }
        };
        mix(&mut doc, route(channels[2].id.clone()));
        let declined = doc.live_mixer_routing_update(&startup).unwrap();
        assert_ne!(declined.graph(), &startup.graph);
        let removed = remove(&mut doc);
        let mut proposal = doc.live_mixer_routing_update(&startup).unwrap();
        assert!(
            proposal
                .resolve_retained_routes(&startup.graph, startup.strip_mutes())
                .is_err()
        );
        doc.replay(&removed.inverse).unwrap();
        let mut restored = doc.live_mixer_routing_update(&startup).unwrap();
        restored
            .resolve_confirmed_routes(&startup.graph, startup.strip_mutes(), false)
            .unwrap();
        assert_eq!(restored.graph(), &startup.graph);
        // Hearing Master on every path still does not prove that the
        // removal was ever applied. The same graph may predate it.
        let mut direct = startup.graph.clone();
        direct.strips[0].output = 2;
        direct.sends[0].destination = 2;
        let mut restore = doc.live_mixer_routing_update(&startup).unwrap();
        restore
            .resolve_confirmed_routes(&direct, startup.strip_mutes(), false)
            .unwrap();
        assert_eq!(restore.graph(), &direct);
        // A status refresh cannot switch receipt ownership under the
        // graph that the desktop already approved.
        assert!(
            restore
                .resolve_confirmed_routes(&direct, startup.strip_mutes(), true)
                .is_err()
        );
        let mut authorized = doc.live_mixer_routing_update(&startup).unwrap();
        authorized
            .resolve_confirmed_routes(&direct, startup.strip_mutes(), true)
            .unwrap();
        assert_eq!(authorized.graph(), declined.graph());
        mix(&mut doc, route(channels[1].id.clone()));
        let mut edit = doc.live_mixer_routing_update(&startup).unwrap();
        edit.resolve_confirmed_routes(&direct, startup.strip_mutes(), false)
            .unwrap();
        if send {
            direct.sends[0].destination = 1;
        } else {
            direct.strips[0].output = 1;
        }
        assert_eq!(edit.graph(), &direct);
    }
}

#[test]
fn explicit_routes_can_reopen_the_return_under_solo_after_undo() {
    for send in [false, true] {
        let xml = if send {
            parallel().replacen("<outChannel>Warm Return", "<outChannel>Master", 1)
        } else {
            parallel().replace("<sendChannel>Warm Return", "<sendChannel>Master")
        };
        let mut doc = load(&xml, "solo-destination");
        let plan = doc.to_realtime_engine_plan().unwrap();
        let startup = doc.prepare_live_mixer_routing(&plan).unwrap();
        let channels = doc.mixer_snapshot().channels;
        let removed = remove(&mut doc);
        let mut current = doc.live_mixer_routing_update(&startup).unwrap();
        current
            .resolve_retained_routes(&startup.graph, startup.strip_mutes())
            .unwrap();
        assert!(current.master_fallback());
        doc.replay(&removed.inverse).unwrap();
        let mut advance = |doc: &ProjectDocument, transferred, expected_gate| {
            let mut next = doc.live_mixer_routing_update(&startup).unwrap();
            next.resolve_confirmed_routes(current.graph(), current.strip_mutes(), transferred)
                .unwrap();
            assert_eq!(next.graph().strips[1].gate, expected_gate);
            current = next;
        };
        advance(&doc, true, 1.);
        gates(&mut doc, channels[0].id.clone(), None, Some(true));
        advance(&doc, false, 1.);
        for (slot, gate) in [(2, 0.), (1, 1.)] {
            let destination = channels[slot].id.clone();
            let edit = if send {
                MixerEdit::SetSendDestination {
                    target: channels[0].post[0].id.clone(),
                    destination,
                }
            } else {
                MixerEdit::SetOutput {
                    target: channels[0].id.clone(),
                    destination,
                }
            };
            mix(&mut doc, edit);
            advance(&doc, false, gate);
        }
    }
}
