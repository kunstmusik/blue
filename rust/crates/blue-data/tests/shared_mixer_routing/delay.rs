use super::*;
use blue_data::project::EffectEdit;

const CODE: &str = "aout1 delay ain1 * 0.125, 0.013\naout2 delay ain2 * -0.25, 0.019";

fn definition(code: &str) -> Vec<EffectEdit> {
    vec![EffectEdit::Definition {
        name: "Stereo delay".into(),
        inputs: 2,
        outputs: 2,
        modern: true,
        code: code.into(),
        comments: String::new(),
    }]
}

fn add(doc: &mut ProjectDocument, code: &str) -> ProjectChange {
    let channels = doc.mixer_snapshot().channels;
    mix(
        doc,
        MixerEdit::AddEffect {
            channel: channels[channels.len() - 2].id.clone(),
            tap: MixerTap::Pre,
            edits: definition(code),
        },
    )
}

fn saved(paired: bool) -> ProjectDocument {
    let mut doc = if paired {
        let mut doc = load(&multi::reversed());
        mix(&mut doc, MixerEdit::AddSubchannel {});
        let channels = doc.mixer_snapshot().channels;
        mix(
            &mut doc,
            MixerEdit::AddSend {
                channel: channels[1].id.clone(),
                tap: MixerTap::Post,
                destination: channels[2].id.clone(),
            },
        );
        doc
    } else {
        saved_send(MixerTap::Post)
    };
    add(&mut doc, CODE);
    load(&doc.project().unwrap().checked_save_xml().unwrap())
}

#[test]
fn reopened_delay_is_bound_once_at_subchannel_pre_and_never_at_master_post() {
    for paired in [false, true] {
        let doc = saved(paired);
        let xml = doc.project().unwrap().save_xml();
        let strips = doc.mixer_snapshot().channels;
        let sub = strips.len() - 2;
        let site = sub * 2;
        let owner = &strips[sub].pre[0].id;
        for meters in [false, true] {
            let (score, plan) = doc.prepare_clips(meters, Default::default()).unwrap();
            let stock = &score.startup.csd_text;
            assert!(doc.prepare_shared_mixer_routing(&score, &plan).is_err());
            assert!(
                doc.prepare_shared_cold_mixer_routing(&score, &plan)
                    .is_err()
            );
            let layout = doc
                .prepare_shared_delay_mixer_routing(&score, &plan)
                .unwrap();
            assert!(layout.matches_shared_plan(&score, &plan));
            assert!(layout.matches_shared_startup_layout(&doc));
            assert_eq!(layout.cold_delay_layout(), Some((48000, 64)));
            assert_eq!(layout.post_site, site + 3);
            assert_eq!(layout.graph.strips.last().unwrap().role, 2);
            assert_eq!(layout.graph.sends.len(), 1);
            let [delay] = layout.initial().processors.as_slice() else {
                panic!("single delay")
            };
            assert!(delay.enabled && delay.stateful.is_some() && delay.binding.is_none());
            assert_eq!(&delay.key, owner);
            let owners = layout.dynamic_owners().unwrap();
            assert_eq!(owners.warm_placement(), Some((site, 0)));
            assert!(!owners.supports_cold_placements());
            assert!(owners.cold_placements().is_empty());
            let [send] = owners.controls() else {
                panic!("single Post Send")
            };
            assert_eq!(send.owner, strips[sub - 1].post[0].id);
            let state = layout.live_state(&plan, &doc).unwrap();
            assert!(state.dynamic_preview(&send.owner, &send.parameter_id, 0.75));
            let source = &layout.csd_text;
            let sites: Vec<_> = source
                .lines()
                .filter_map(|line| line.strip_prefix(";@blue-live-mixer-site"))
                .collect();
            assert_eq!(sites.len(), site + 4);
            assert_eq!(sites[site], " 0");
            assert_eq!(sites[site - 1], " 1024");
            assert!(sites[layout.post_site].is_empty());
            assert_eq!(source.matches("blueWarm[0] create opcoderef(").count(), 1);
            assert_eq!(source.matches("init blueWarm[0],").count(), 1);
            assert!(stock.contains("aBlueWet0_0, aBlueWet0_1 = blueEffect0("));
            assert!(!source.contains("aBlueWet0_0, aBlueWet0_1 = blueEffect0("));
            assert_eq!(
                source.split_once("<CsScore>").unwrap().1,
                stock.split_once("<CsScore>").unwrap().1
            );
            assert_eq!(score.startup.csd_text, plan.playback.csd_text);
            assert_eq!(score.startup.meter_binding_map.is_some(), meters);
            let (other, foreign) = doc.prepare_clips(meters, Default::default()).unwrap();
            assert!(
                doc.prepare_shared_delay_mixer_routing(&other, &plan)
                    .is_err()
            );
            assert!(!layout.matches_shared_plan(&score, &foreign));
            let mut changed = plan.clone();
            changed.playback.csd_text.push(' ');
            assert!(
                doc.prepare_shared_delay_mixer_routing(&score, &changed)
                    .is_err()
            );
        }
        assert_eq!(doc.project().unwrap().save_xml(), xml);
    }
}

#[test]
fn ordered_dispatch_does_not_claim_private_gain_ports_for_a_saved_delay() {
    let xml = saved(false).project().unwrap().save_xml().replace(
        "blueMixerOut aTone, aTone",
        "gk_BlueMixerRackProbe init 1\nblueMixerOut aTone, aTone",
    );
    let doc = load(&xml);
    let (score, plan) = doc.prepare_clips(false, Default::default()).unwrap();
    assert!(plan.playback.csd_text.contains("gk_BlueMixerRackProbe"));
    let startup = doc
        .prepare_shared_delay_mixer_routing(&score, &plan)
        .unwrap();
    assert_eq!(
        startup.dynamic_owners().unwrap().saved_delay_present(),
        Some(true)
    );
}

#[test]
fn retarget_and_bypass_retain_the_confirmed_delay_through_history() {
    let mut doc = saved(false);
    let (score, plan) = doc.prepare_clips(true, Default::default()).unwrap();
    let layout = doc
        .prepare_shared_delay_mixer_routing(&score, &plan)
        .unwrap();
    let mut owners = layout.dynamic_owners().unwrap();
    let [source, sub, master] = doc.mixer_snapshot().channels.try_into().unwrap();
    let send = source.post[0].id.clone();
    let effect = sub.pre[0].id.clone();
    let mut check = |doc: &ProjectDocument, destination, enabled, wet| {
        let mut candidate = doc.live_mixer_routing_update(&layout).unwrap();
        assert!(owners.matches_warm_placement(&candidate));
        owners = candidate.resolve_dynamic(&owners, 8, 8).unwrap();
        assert_eq!(owners.warm_placement(), Some((2, 0)));
        let route = &candidate.graph().sends[0];
        assert_eq!(
            (route.destination, route.enabled, route.amount),
            (destination, enabled, 0.375)
        );
        let mut expected = layout.initial().processors[0].clone();
        expected.enabled = wet;
        assert_eq!(candidate.effect().processors, [expected]);
        layout.live_state(&plan, doc).unwrap();
    };
    check(&doc, 1, true, true);
    let retarget = mix(
        &mut doc,
        MixerEdit::SetSendDestination {
            target: send.clone(),
            destination: master.id,
        },
    );
    check(&doc, 2, true, true);
    assert!(!layout.matches_shared_startup_layout(&doc));
    assert!(
        doc.prepare_shared_delay_mixer_routing(&score, &plan)
            .is_err()
    );
    let redo = doc.replay(&retarget.inverse).unwrap();
    check(&doc, 1, true, true);
    assert!(layout.matches_shared_startup_layout(&doc));
    let undo = doc.replay(&redo.inverse).unwrap();
    check(&doc, 2, true, true);
    doc.replay(&undo.inverse).unwrap();
    for (target, enabled, wet) in [(effect, true, false), (send, false, true)] {
        let bypass = mix(
            &mut doc,
            MixerEdit::SetEntryEnabled {
                target,
                enabled: false,
            },
        );
        assert!(!layout.matches_shared_startup_layout(&doc));
        check(&doc, 1, enabled, wet);
        doc.replay(&bypass.inverse).unwrap();
        assert!(layout.matches_shared_startup_layout(&doc));
        check(&doc, 1, true, true);
    }
}

#[test]
fn changed_delay_owner_code_site_and_other_topology_require_replay() {
    let mut doc = saved(false);
    let (score, plan) = doc.prepare_clips(false, Default::default()).unwrap();
    let layout = doc
        .prepare_shared_delay_mixer_routing(&score, &plan)
        .unwrap();
    let channels = doc.mixer_snapshot().channels;
    let target = channels[1].pre[0].id.clone();
    for edit in [
        MixerEdit::EditEffect {
            target: target.clone(),
            edits: definition(&CODE.replace("0.013", "0.014")),
        },
        MixerEdit::MoveEntry {
            target: target.clone(),
            tap: MixerTap::Post,
            index: 0,
        },
        MixerEdit::DuplicateSend {
            target: channels[0].post[0].id.clone(),
        },
        MixerEdit::MoveEntry {
            target: channels[0].post[0].id.clone(),
            tap: MixerTap::Pre,
            index: 0,
        },
    ] {
        let op = mix(&mut doc, edit);
        assert!(doc.live_mixer_routing_update(&layout).is_err());
        assert!(!layout.matches_shared_startup_layout(&doc));
        doc.replay(&op.inverse).unwrap();
        doc.live_mixer_routing_update(&layout).unwrap();
    }
    let remove = mix(&mut doc, MixerEdit::RemoveEntry { target });
    let removal = doc.live_mixer_routing_update(&layout).unwrap();
    assert!(removal.effect().processors.is_empty());
    let replace = add(&mut doc, CODE);
    assert!(doc.live_mixer_routing_update(&layout).is_err());
    doc.replay(&replace.inverse).unwrap();
    doc.replay(&remove.inverse).unwrap();
    doc.live_mixer_routing_update(&layout).unwrap();
    for code in [
        // These lanes can enter an ordinary ordered rack but do not
        // qualify as the retained independent delay.
        "aout1 = ain1 * 0.5\naout2 = ain2 * 0.25".into(),
        // This is a valid stateful Score processor. Its crossing feedback
        // paths cannot stand in for two independent shared delay taps.
        include_str!("../../../../fixtures/live-delay.blue")
            .split_once("<code>")
            .unwrap()
            .1
            .split_once("</code>")
            .unwrap()
            .0
            .into(),
        "aout1 delay ain1, .005\naout2 delay ain2, .005".into(),
        CODE.replace("0.013", "0.0001"),
        CODE.replace("0.019", "1.001"),
        CODE.replace("-0.25", "-1.01"),
        CODE.replace("0.125", "0.5 * 0.25"),
        CODE.replace("0.125", "1e309"),
        CODE.replace("ain1", "ain2"),
        format!("{CODE}\naout1 = ain2"),
    ] {
        let mut rejected = saved_send(MixerTap::Post);
        add(&mut rejected, &code);
        let (score, plan) = rejected.prepare_clips(false, Default::default()).unwrap();
        assert!(
            rejected
                .prepare_shared_delay_mixer_routing(&score, &plan)
                .is_err()
        );
    }
}

#[test]
fn parallel_send_preserves_the_saved_token_and_delay_across_independent_edits() {
    for tap in [MixerTap::Pre, MixerTap::Post] {
        let mut doc = saved(false);
        let (score, plan) = doc.prepare_clips(true, Default::default()).unwrap();
        let layout = doc
            .prepare_shared_delay_mixer_routing(&score, &plan)
            .unwrap();
        let mut owners = layout.dynamic_owners().unwrap();
        let original = owners.controls()[0].clone();
        let mut check = |doc: &ProjectDocument, amount, extra: Option<(&str, f64)>| {
            let mut candidate = doc.live_mixer_routing_update(&layout).unwrap();
            owners = candidate.resolve_dynamic(&owners, 8, 8).unwrap();
            assert_eq!(owners.warm_placement(), Some((2, 0)));
            assert_eq!(candidate.effect().processors, layout.initial().processors);
            let mut saved = original.clone();
            saved.amount = amount;
            assert!(owners.controls().contains(&saved));
            let graph = candidate.graph();
            assert_eq!(graph.strips.last().unwrap().slot, 2);
            assert_eq!(graph.sends.len(), 1 + usize::from(extra.is_some()));
            let route = graph.sends.iter().find(|s| s.token == saved.token).unwrap();
            assert_eq!((route.destination, route.amount), (1, amount));
            if let Some((id, value)) = extra {
                let other = owners.controls().iter().find(|c| c.owner == id).unwrap();
                assert_ne!(other.token, saved.token);
                assert_eq!(other.amount, value);
                let route = graph.sends.iter().find(|s| s.token == other.token).unwrap();
                assert_eq!((route.destination, route.amount), (3, value));
            }
            let state = layout.live_state(&plan, doc).unwrap();
            for control in owners.controls() {
                assert!(state.dynamic_preview(
                    &control.owner,
                    &control.parameter_id,
                    control.amount
                ));
            }
        };
        let sub = mix(&mut doc, MixerEdit::AddSubchannel {});
        check(&doc, 0.375, None);
        assert!(!layout.matches_shared_startup_layout(&doc));
        let [source, _, room, _] = doc.mixer_snapshot().channels.try_into().unwrap();
        let send = mix(
            &mut doc,
            MixerEdit::AddSend {
                channel: source.id,
                tap,
                destination: room.id,
            },
        );
        let source = &doc.mixer_snapshot().channels[0];
        let extra = source
            .pre
            .iter()
            .chain(&source.post)
            .find(|e| e.id != original.owner)
            .unwrap()
            .id
            .clone();
        let amount = mix(
            &mut doc,
            MixerEdit::SetSendAmount {
                target: extra.clone(),
                amount: 0.25,
            },
        );
        check(&doc, 0.375, Some((&extra, 0.25)));
        let moved = mix(
            &mut doc,
            MixerEdit::MoveSend {
                target: extra.clone(),
                channel: source.id.clone(),
                tap: if tap == MixerTap::Pre {
                    MixerTap::Post
                } else {
                    MixerTap::Pre
                },
            },
        );
        check(&doc, 0.375, Some((&extra, 0.25)));
        doc.replay(&moved.inverse).unwrap();
        let saved_edit = mix(
            &mut doc,
            MixerEdit::SetSendAmount {
                target: original.owner.clone(),
                amount: 0.625,
            },
        );
        check(&doc, 0.625, Some((&extra, 0.25)));
        doc.replay(&saved_edit.inverse).unwrap();
        check(&doc, 0.375, Some((&extra, 0.25)));
        doc.replay(&amount.inverse).unwrap();
        let redo_send = doc.replay(&send.inverse).unwrap();
        check(&doc, 0.375, None);
        let redo_sub = doc.replay(&sub.inverse).unwrap();
        check(&doc, 0.375, None);
        assert!(layout.matches_shared_startup_layout(&doc));
        doc.replay(&redo_sub.inverse).unwrap();
        doc.replay(&redo_send.inverse).unwrap();
        mix(
            &mut doc,
            MixerEdit::SetSendAmount {
                target: extra.clone(),
                amount: 0.5,
            },
        );
        check(&doc, 0.375, Some((&extra, 0.5)));
    }
}

#[test]
fn parallel_path_cannot_replace_or_redirect_the_protected_owners() {
    let mut doc = saved(false);
    let (score, plan) = doc.prepare_clips(false, Default::default()).unwrap();
    let layout = doc
        .prepare_shared_delay_mixer_routing(&score, &plan)
        .unwrap();
    mix(&mut doc, MixerEdit::AddSubchannel {});
    let [source, delay, room, _] = doc.mixer_snapshot().channels.try_into().unwrap();
    let original = source.post[0].id.clone();
    mix(
        &mut doc,
        MixerEdit::AddSend {
            channel: source.id.clone(),
            tap: MixerTap::Pre,
            destination: room.id.clone(),
        },
    );
    let second = doc.mixer_snapshot().channels[0].pre[0].id.clone();
    for edit in [
        MixerEdit::AddSubchannel {},
        MixerEdit::SetSendDestination {
            target: second,
            destination: delay.id.clone(),
        },
        MixerEdit::SetSendDestination {
            target: original.clone(),
            destination: room.id,
        },
        MixerEdit::RemoveEntry {
            target: delay.pre[0].id.clone(),
        },
    ] {
        let change = mix(&mut doc, edit);
        assert!(doc.live_mixer_routing_update(&layout).is_err());
        doc.replay(&change.inverse).unwrap();
        doc.live_mixer_routing_update(&layout).unwrap();
    }
    mix(&mut doc, MixerEdit::RemoveEntry { target: original });
    assert!(doc.live_mixer_routing_update(&layout).is_err());
    mix(
        &mut doc,
        MixerEdit::AddSend {
            channel: source.id,
            tap: MixerTap::Post,
            destination: delay.id,
        },
    );
    assert!(doc.live_mixer_routing_update(&layout).is_err());
}

fn move_to_master(doc: &mut ProjectDocument) -> ProjectChange {
    let channels = doc.mixer_snapshot().channels;
    let master = channels.len() - 1;
    mix(
        doc,
        MixerEdit::MoveEntryTo {
            target: channels[master - 1].pre[0].id.clone(),
            channel: channels[master].id.clone(),
            tap: MixerTap::Post,
            index: 0,
        },
    )
}

#[test]
fn saved_delay_moves_to_master_and_back_on_the_same_receipt_lineage() {
    for paired in [false, true] {
        let mut doc = saved(paired);
        let (score, plan) = doc.prepare_clips(true, Default::default()).unwrap();
        let layout = doc
            .prepare_shared_delay_mixer_routing(&score, &plan)
            .unwrap();
        let home = layout.post_site - 3;
        assert_eq!(layout.startup_warm_transfer(), Some((home, 0)));
        let initial = layout.dynamic_owners().unwrap();
        let mut stale = doc.live_mixer_routing_update(&layout).unwrap();
        let moved = move_to_master(&mut doc);
        assert!(!layout.matches_shared_startup_layout(&doc));
        let mut transfer = doc.live_mixer_routing_update(&layout).unwrap();
        assert!(!initial.matches_warm_placement(&transfer));
        assert_eq!(transfer.warm_transfer(), None);
        let master = transfer.resolve_dynamic(&initial, 8, 8).unwrap();
        assert_eq!(master.warm_placement(), Some((layout.post_site, 0)));
        assert_eq!(master.controls(), initial.controls());
        assert_eq!(transfer.graph(), &layout.graph);
        assert_eq!(transfer.effect().processors, layout.initial().processors);
        assert!(stale.resolve_dynamic(&master, 8, 8).is_err());
        layout.live_state(&plan, &doc).unwrap();

        let redo = doc.replay(&moved.inverse).unwrap();
        assert!(layout.matches_shared_startup_layout(&doc));
        let mut returning = doc.live_mixer_routing_update(&layout).unwrap();
        assert_eq!(returning.warm_transfer(), Some((home, 0)));
        let restored = returning.resolve_dynamic(&master, 8, 8).unwrap();
        assert_eq!(restored.warm_placement(), initial.warm_placement());
        assert_eq!(restored.controls(), initial.controls());
        doc.replay(&redo.inverse).unwrap();
        let mut again = doc.live_mixer_routing_update(&layout).unwrap();
        let next = again.resolve_dynamic(&restored, 8, 8).unwrap();
        assert_eq!(next.warm_placement(), master.warm_placement());
        assert_eq!(next.controls(), master.controls());
    }
}

#[test]
fn transfer_refuses_combined_edits_and_unrelated_receipts() {
    let mut doc = saved(false);
    let (score, plan) = doc.prepare_clips(false, Default::default()).unwrap();
    let layout = doc
        .prepare_shared_delay_mixer_routing(&score, &plan)
        .unwrap();
    let owners = layout.dynamic_owners().unwrap();
    let foreign = doc
        .prepare_shared_delay_mixer_routing(&score, &plan)
        .unwrap()
        .dynamic_owners()
        .unwrap();
    let [source, sub, master] = doc.mixer_snapshot().channels.try_into().unwrap();
    let effect = sub.pre[0].id.clone();
    let send = source.post[0].id.clone();
    let moved = move_to_master(&mut doc);
    assert!(
        doc.live_mixer_routing_update(&layout)
            .unwrap()
            .resolve_dynamic(&foreign, 8, 8)
            .is_err()
    );
    for edit in [
        MixerEdit::SetChannelGates {
            target: master.id.clone(),
            muted: Some(true),
            solo: None,
        },
        MixerEdit::SetSendAmount {
            target: send.clone(),
            amount: 0.75,
        },
    ] {
        let change = mix(&mut doc, edit);
        let mut candidate = doc.live_mixer_routing_update(&layout).unwrap();
        assert!(candidate.resolve_dynamic(&owners, 8, 8).is_err());
        doc.replay(&change.inverse).unwrap();
    }
    for edit in [
        MixerEdit::AddSubchannel {},
        MixerEdit::SetEntryEnabled {
            target: send.clone(),
            enabled: false,
        },
        MixerEdit::SetSendDestination {
            target: send,
            destination: master.id,
        },
        MixerEdit::SetEntryEnabled {
            target: effect.clone(),
            enabled: false,
        },
        MixerEdit::EditEffect {
            target: effect.clone(),
            edits: definition(&CODE.replace("0.013", "0.014")),
        },
        MixerEdit::MoveEntryTo {
            target: effect.clone(),
            channel: source.id,
            tap: MixerTap::Pre,
            index: 0,
        },
    ] {
        let change = mix(&mut doc, edit);
        assert!(doc.live_mixer_routing_update(&layout).is_err());
        doc.replay(&change.inverse).unwrap();
    }
    let master = doc
        .live_mixer_routing_update(&layout)
        .unwrap()
        .resolve_dynamic(&owners, 8, 8)
        .unwrap();
    doc.replay(&moved.inverse).unwrap();
    let bypass = mix(
        &mut doc,
        MixerEdit::SetEntryEnabled {
            target: effect,
            enabled: false,
        },
    );
    assert!(
        doc.live_mixer_routing_update(&layout)
            .unwrap()
            .resolve_dynamic(&master, 8, 8)
            .is_err()
    );
    doc.replay(&bypass.inverse).unwrap();
    let restored = doc
        .live_mixer_routing_update(&layout)
        .unwrap()
        .resolve_dynamic(&master, 8, 8)
        .unwrap();
    assert_eq!(restored.warm_placement(), owners.warm_placement());
}

#[test]
fn standalone_compiled_fader_edits_do_not_stale_the_delay_route_receipt() {
    for index in 0..3 {
        let mut doc = saved(false);
        let (score, plan) = doc.prepare_clips(false, Default::default()).unwrap();
        let layout = doc
            .prepare_shared_delay_mixer_routing(&score, &plan)
            .unwrap();
        let owners = layout.dynamic_owners().unwrap();
        let target = doc.mixer_snapshot().channels[index].id.clone();
        mix(
            &mut doc,
            MixerEdit::SetChannelLevel {
                target,
                level: -9.0,
            },
        );
        // The compiled writer publishes separately. Keep the last routing
        // receipt, which still reflects the startup level.
        layout.live_state(&plan, &doc).unwrap();
        assert_ne!(layout.graph.strips[index].level_db, -9.0);
        move_to_master(&mut doc);
        let mut transfer = doc.live_mixer_routing_update(&layout).unwrap();
        let moved = transfer.resolve_dynamic(&owners, 8, 8).unwrap();
        assert_eq!(moved.warm_placement(), Some((layout.post_site, 0)));
        assert_eq!(transfer.graph().strips[index].level_db, -9.0);
        assert_eq!(moved.controls(), owners.controls());
    }
}

#[test]
fn saved_delay_retirement_changes_presence_only_on_a_full_receipt() {
    let mut doc = saved(false);
    let (score, plan) = doc.prepare_clips(false, Default::default()).unwrap();
    let layout = doc
        .prepare_shared_delay_mixer_routing(&score, &plan)
        .unwrap();
    let original = layout.dynamic_owners().unwrap();
    let target = layout.initial().processors[0].key.clone();
    assert_eq!(original.saved_delay_present(), Some(true));
    assert!(!original.saved_delay_restored());
    let source = &layout.csd_text;
    assert_eq!(source.matches("opcode blueMixerColdApply,").count(), 1);
    // Every compiled tap except Master Post, plus the two fresh
    // Subchannel taps, uses the same ordered processor dispatch.
    let taps: Vec<_> = source
        .split("kBlueSite = kBlueRouteSlot * 2 + ")
        .skip(1)
        .collect();
    assert_eq!(taps.len(), layout.post_site + 2);
    for tap in taps {
        let body = tap.split_once("kBlueIndex += 1").unwrap().0;
        assert_eq!(body.matches("perf blueWarm[kBlueToken],").count(), 1);
        assert_eq!(body.matches("kBlueColdOk blueMixerColdApply").count(), 1);
    }

    let (_, post) = source
        .split_once(&format!("kMixCount blueMixerCount {}\n", layout.post_site))
        .unwrap();
    assert!(post.contains("kMixEntry <= -18 && kMixEntry >= -33"));
    assert!(post.contains("gaBlueMixerColdIn1_15 = ga_bluesub_Master_0"));
    assert!(post.contains("kMixColdStatus perf blueMixerColdInstr15"));

    let mut confirmed = original.clone();
    for _ in 0..2 {
        let removal = mix(
            &mut doc,
            MixerEdit::RemoveEntry {
                target: target.clone(),
            },
        );
        let mut pending = doc.live_mixer_routing_update(&layout).unwrap();
        assert!(pending.effect().processors.is_empty());
        assert!(!layout.matches_shared_startup_layout(&doc));
        let mut gates = doc.live_mixer_routing_gates(&layout).unwrap();
        assert!(!confirmed.matches_warm_placement(&gates));
        assert!(gates.resolve_dynamic(&confirmed, 8, 8).is_err());
        assert!(!confirmed.matches_warm_placement(&pending));
        let absent = pending.resolve_dynamic(&confirmed, 8, 8).unwrap();
        assert_eq!(confirmed.saved_delay_present(), Some(true));
        assert_eq!(absent.saved_delay_present(), Some(false));
        assert_eq!(absent.warm_placement(), Some((2, 0)));
        assert_eq!(absent.controls(), original.controls());
        assert!(absent.matches_warm_placement(&doc.live_mixer_routing_gates(&layout).unwrap()));
        layout.live_state(&plan, &doc).unwrap();
        let mut stale = doc.live_mixer_routing_update(&layout).unwrap();
        doc.replay(&removal.inverse).unwrap();
        let mut undo = doc.live_mixer_routing_update(&layout).unwrap();
        assert_eq!(undo.effect().processors, layout.initial().processors);
        assert!(!absent.matches_warm_placement(&undo));
        assert!(!absent.matches_warm_placement(&doc.live_mixer_routing_gates(&layout).unwrap()));
        let (_, cold) = undo.effect().processors[0].cold_definition().unwrap();
        assert!(cold.contains("delay gaBlueMixerColdIn1 * 0.125, 0.013"));
        assert!(cold.contains("delay gaBlueMixerColdIn2 * -0.25, 0.019"));
        confirmed = undo.resolve_dynamic(&absent, 8, 8).unwrap();
        assert!(confirmed.saved_delay_restored());
        assert_eq!(confirmed.controls(), original.controls());
        assert!(stale.resolve_dynamic(&confirmed, 8, 8).is_err());

        let mut stale_home = doc.live_mixer_routing_update(&layout).unwrap();
        let moved = move_to_master(&mut doc);
        let [source, _, master_strip] = doc.mixer_snapshot().channels.try_into().unwrap();
        for edit in [
            MixerEdit::SetChannelGates {
                target: master_strip.id,
                muted: Some(true),
                solo: None,
            },
            MixerEdit::SetSendAmount {
                target: source.post[0].id.clone(),
                amount: 0.75,
            },
        ] {
            let edit = mix(&mut doc, edit);
            let mut combined = doc.live_mixer_routing_update(&layout).unwrap();
            assert!(combined.resolve_dynamic(&confirmed, 8, 8).is_err());
            doc.replay(&edit.inverse).unwrap();
        }
        let mut transfer = doc.live_mixer_routing_update(&layout).unwrap();
        assert_eq!(transfer.effect().processors, layout.initial().processors);
        assert!(!confirmed.matches_warm_placement(&transfer));
        assert!(transfer.clone().resolve_dynamic(&absent, 8, 8).is_err());
        let master = transfer.resolve_dynamic(&confirmed, 8, 8).unwrap();
        assert!(master.saved_delay_restored());
        assert_eq!(master.warm_placement(), Some((layout.post_site, 0)));
        assert_eq!(master.controls(), original.controls());
        assert_eq!(transfer.graph(), &layout.graph);
        assert!(stale_home.resolve_dynamic(&master, 8, 8).is_err());

        let remove_away = mix(
            &mut doc,
            MixerEdit::RemoveEntry {
                target: target.clone(),
            },
        );
        assert!(
            doc.live_mixer_routing_update(&layout)
                .unwrap()
                .resolve_dynamic(&master, 8, 8)
                .is_err()
        );
        doc.replay(&remove_away.inverse).unwrap();
        doc.replay(&moved.inverse).unwrap();
        let mut returning = doc.live_mixer_routing_update(&layout).unwrap();
        assert_eq!(returning.effect().processors, layout.initial().processors);
        confirmed = returning.resolve_dynamic(&master, 8, 8).unwrap();
        assert!(confirmed.saved_delay_restored());
        assert_eq!(confirmed.warm_placement(), original.warm_placement());
        assert_eq!(confirmed.controls(), original.controls());
    }
    mix(
        &mut doc,
        MixerEdit::SetEntryEnabled {
            target,
            enabled: false,
        },
    );
    assert!(
        doc.live_mixer_routing_update(&layout)
            .unwrap()
            .resolve_dynamic(&confirmed, 8, 8)
            .is_err()
    );
}

#[test]
fn saved_delay_unconfirmed_removal_does_not_retire_the_original() {
    let mut doc = saved(false);
    let (score, plan) = doc.prepare_clips(false, Default::default()).unwrap();
    let layout = doc
        .prepare_shared_delay_mixer_routing(&score, &plan)
        .unwrap();
    let original = layout.dynamic_owners().unwrap();
    let [source, room, _] = doc.mixer_snapshot().channels.try_into().unwrap();
    let removal = mix(
        &mut doc,
        MixerEdit::RemoveEntry {
            target: room.pre[0].id.clone(),
        },
    );
    let mut pending = doc.live_mixer_routing_update(&layout).unwrap();
    let rejected = pending.resolve_dynamic(&original, 8, 8).unwrap();
    assert_eq!(rejected.saved_delay_present(), Some(false));
    for edit in [
        MixerEdit::SetChannelGates {
            target: room.id,
            muted: Some(true),
            solo: None,
        },
        MixerEdit::SetSendAmount {
            target: source.post[0].id.clone(),
            amount: 0.5,
        },
    ] {
        let change = mix(&mut doc, edit);
        let mut candidate = doc.live_mixer_routing_update(&layout).unwrap();
        assert!(candidate.resolve_dynamic(&original, 8, 8).is_err());
        doc.replay(&change.inverse).unwrap();
    }
    let replacement = add(&mut doc, CODE);
    assert!(doc.live_mixer_routing_update(&layout).is_err());
    doc.replay(&replacement.inverse).unwrap();
    doc.replay(&removal.inverse).unwrap();
    let mut undo = doc.live_mixer_routing_update(&layout).unwrap();
    let still_original = undo.resolve_dynamic(&original, 8, 8).unwrap();
    assert_eq!(still_original.saved_delay_present(), Some(true));
    assert!(!still_original.saved_delay_restored());
    mix(
        &mut doc,
        MixerEdit::EditEffect {
            target: room.pre[0].id.clone(),
            edits: definition(&CODE.replace("0.013", "0.0130")),
        },
    );
    assert!(doc.live_mixer_routing_update(&layout).is_err());
}

#[test]
fn whole_delay_strip_keeps_the_send_and_restores_fresh_owners_through_history() {
    for paired in [false, true] {
        let mut doc = saved(paired);
        let original = doc.mixer_snapshot();
        let sub = original.channels.len() - 2;
        let room = &original.channels[sub].id;
        let parameter = doc
            .mixer_control_parameter_id(room, None)
            .unwrap()
            .to_owned();
        let savepoint = doc.history_state();
        let xml = doc.project().unwrap().checked_save_xml().unwrap();
        let (score, plan) = doc.prepare_clips(true, Default::default()).unwrap();
        let layout = doc
            .prepare_shared_delay_mixer_routing(&score, &plan)
            .unwrap();
        let mut owners = layout.dynamic_owners().unwrap();
        let mut lifetime = layout.graph.strips[sub].incarnation;
        let mut revision = doc.revision();
        let edge = &original.channels[sub - 1].post[0];
        let original_send = edge.send.as_ref().unwrap();
        let mut removal = mix(
            &mut doc,
            MixerEdit::RemoveSubchannel {
                target: room.clone(),
            },
        );
        for cycle in 0..2 {
            revision += 1;
            assert_eq!(doc.revision(), revision);
            assert_ne!(doc.history_state(), savepoint);
            let removed = doc.project().unwrap().checked_save_xml().unwrap();
            let reopened = load(&removed);
            assert_eq!(
                reopened.project().unwrap().checked_save_xml().unwrap(),
                removed
            );
            let reduced = doc.mixer_snapshot();
            let persisted = reopened.mixer_snapshot();
            for mixer in [&reduced, &persisted] {
                assert_eq!(mixer.channels.len(), original.channels.len() - 1);
                let [post] = mixer.channels[sub - 1].post.as_slice() else {
                    panic!("only the original Post Send should remain")
                };
                let mut expected = original_send.clone();
                expected.destination = Some(mixer.channels.last().unwrap().id.clone());
                assert_eq!(post.name, "Master");
                assert_eq!(post.send.as_ref(), Some(&expected));
            }
            assert_eq!(reduced.channels[sub - 1].post[0].id, edge.id);
            assert_eq!(reduced.channels.last(), original.channels.last());
            assert!(!layout.matches_shared_startup_layout(&doc));
            let absent = layout.installed_controls(&plan, &doc).unwrap();
            assert!(absent.manual_preview(room, &parameter, -3.).is_err());
            let mut drop_strip = doc.live_mixer_routing_update(&layout).unwrap();
            let mut stale = drop_strip.clone();
            assert!(drop_strip.effect().processors.is_empty());
            let deleted = drop_strip.resolve_dynamic(&owners, 8, 8).unwrap();
            assert_eq!(deleted.controls(), owners.controls());
            let mut expected = layout.graph.clone();
            expected.strips.remove(sub);
            expected.sends[0].destination = expected.strips.last().unwrap().slot;
            assert_eq!(drop_strip.graph(), &expected);
            assert_eq!(drop_strip.graph().strips.last().unwrap().role, 2);
            // A gate-only projection cannot perform the removal.
            let mut gates = doc.live_mixer_routing_gates(&layout).unwrap();
            assert!(gates.resolve_dynamic(&owners, 8, 8).is_err());
            let mut confirmed_gates = doc.live_mixer_routing_gates(&layout).unwrap();
            confirmed_gates.resolve_dynamic(&deleted, 8, 8).unwrap();
            assert_eq!(confirmed_gates.graph(), &expected);

            let redo = doc.replay(&removal.inverse).unwrap();
            revision += 1;
            assert_eq!(doc.revision(), revision);
            assert_eq!(doc.history_state(), savepoint);
            let restored_xml = doc.project().unwrap().checked_save_xml().unwrap();
            assert_eq!(restored_xml, xml);
            assert_eq!(doc.mixer_snapshot(), original);
            let reopened = load(&restored_xml);
            assert_eq!(reopened.project().unwrap().checked_save_xml().unwrap(), xml);
            let (clips, playback) = reopened.prepare_clips(true, Default::default()).unwrap();
            let restart = reopened
                .prepare_shared_delay_mixer_routing(&clips, &playback)
                .unwrap();
            assert_eq!(restart.graph, layout.graph);
            assert!(layout.matches_shared_startup_layout(&doc));
            let mut undo = doc.live_mixer_routing_update(&layout).unwrap();
            assert_eq!(undo.effect().processors, layout.initial().processors);
            owners = undo.resolve_dynamic(&deleted, 8, 8).unwrap();
            assert_eq!(owners.controls(), deleted.controls());
            let mut expected = layout.graph.clone();
            let fresh = undo.graph().strips[sub].incarnation;
            assert!(fresh > lifetime);
            lifetime = fresh;
            expected.strips[sub].incarnation = fresh;
            assert_eq!(undo.graph(), &expected);
            assert!(stale.resolve_dynamic(&owners, 8, 8).is_err());
            let restored = layout.installed_controls(&plan, &doc).unwrap();
            restored.manual_preview(room, &parameter, -3.).unwrap();
            if cycle == 0 {
                removal = doc.replay(&redo.inverse).unwrap();
            }
        }
    }
}

#[test]
fn whole_delay_strip_refuses_unrelated_edits_and_an_inactive_processor() {
    let mut doc = saved(false);
    let (score, plan) = doc.prepare_clips(false, Default::default()).unwrap();
    let layout = doc
        .prepare_shared_delay_mixer_routing(&score, &plan)
        .unwrap();
    let owners = layout.dynamic_owners().unwrap();
    let [source, room, master] = doc.mixer_snapshot().channels.try_into().unwrap();
    let bypass = mix(
        &mut doc,
        MixerEdit::SetEntryEnabled {
            target: room.pre[0].id.clone(),
            enabled: false,
        },
    );
    let inactive = doc
        .live_mixer_routing_update(&layout)
        .unwrap()
        .resolve_dynamic(&owners, 8, 8)
        .unwrap();
    doc.replay(&bypass.inverse).unwrap();
    let removal = mix(
        &mut doc,
        MixerEdit::RemoveSubchannel {
            target: room.id.clone(),
        },
    );
    let mut drop_strip = doc.live_mixer_routing_update(&layout).unwrap();
    assert!(drop_strip.resolve_dynamic(&inactive, 8, 8).is_err());
    for edit in [
        MixerEdit::SetChannelGates {
            target: master.id,
            muted: Some(true),
            solo: None,
        },
        MixerEdit::SetChannelLevel {
            target: source.id,
            level: -7.,
        },
        MixerEdit::SetSendAmount {
            target: source.post[0].id.clone(),
            amount: 0.75,
        },
    ] {
        let change = mix(&mut doc, edit);
        let mut altered = doc.live_mixer_routing_update(&layout).unwrap();
        assert!(altered.resolve_dynamic(&owners, 8, 8).is_err());
        doc.replay(&change.inverse).unwrap();
    }
    let deleted = doc
        .live_mixer_routing_update(&layout)
        .unwrap()
        .resolve_dynamic(&owners, 8, 8)
        .unwrap();
    doc.replay(&removal.inverse).unwrap();
    for edit in [
        MixerEdit::SetChannelLevel {
            target: room.id.clone(),
            level: -7.,
        },
        MixerEdit::SetChannelGates {
            target: room.id,
            muted: Some(true),
            solo: None,
        },
        MixerEdit::SetEntryEnabled {
            target: room.pre[0].id.clone(),
            enabled: false,
        },
    ] {
        let change = mix(&mut doc, edit);
        let mut altered = doc.live_mixer_routing_update(&layout).unwrap();
        assert!(altered.resolve_dynamic(&deleted, 8, 8).is_err());
        doc.replay(&change.inverse).unwrap();
    }
    let mut recovered = doc.live_mixer_routing_update(&layout).unwrap();
    let restored = recovered.resolve_dynamic(&deleted, 8, 8).unwrap();
    assert_eq!(restored.controls(), owners.controls());
    assert_eq!(recovered.effect().processors, layout.initial().processors);
    assert!(recovered.graph().strips[1].incarnation > layout.graph.strips[1].incarnation);
}

#[test]
fn removing_and_restoring_the_delay_strip_requires_the_independent_fader_receipt() {
    for index in 0..3 {
        let mut doc = saved(false);
        let (score, plan) = doc.prepare_clips(false, Default::default()).unwrap();
        let layout = doc
            .prepare_shared_delay_mixer_routing(&score, &plan)
            .unwrap();
        let owners = layout.dynamic_owners().unwrap();
        let before = layout.live_state(&plan, &doc).unwrap();
        let (_, other_plan) = doc.prepare_clips(false, Default::default()).unwrap();
        let other_before = other_plan.live_state(&doc).unwrap();
        let channels = doc.mixer_snapshot().channels;
        mix(
            &mut doc,
            MixerEdit::SetChannelLevel {
                target: channels[index].id.clone(),
                level: -9.,
            },
        );
        let controls = before
            .update_to(&layout.live_state(&plan, &doc).unwrap())
            .unwrap();
        assert_eq!(controls.values.len(), 1);
        let foreign = other_before
            .update_to(&other_plan.live_state(&doc).unwrap())
            .unwrap();
        assert_eq!(foreign.values.len(), 1);
        let removal = mix(
            &mut doc,
            MixerEdit::RemoveSubchannel {
                target: channels[1].id.clone(),
            },
        );
        let mut remove = doc.live_mixer_routing_update(&layout).unwrap();
        if index != 1 {
            remove.confirm_compiled_faders(&doc, &foreign.values);
            assert!(remove.clone().resolve_dynamic(&owners, 8, 8).is_err());
        }
        remove.confirm_compiled_faders(&doc, &controls.values);
        let deleted = remove.resolve_dynamic(&owners, 8, 8).unwrap();
        doc.replay(&removal.inverse).unwrap();
        let mut undo = doc.live_mixer_routing_update(&layout).unwrap();
        if index == 1 {
            undo.confirm_compiled_faders(&doc, &foreign.values);
            assert!(undo.clone().resolve_dynamic(&deleted, 8, 8).is_err());
        }
        // Even a real receipt cannot authorize a different simultaneous trim.
        let mut changed = doc.clone();
        mix(
            &mut changed,
            MixerEdit::SetChannelLevel {
                target: channels[index].id.clone(),
                level: -7.,
            },
        );
        let mut compound = changed.live_mixer_routing_update(&layout).unwrap();
        compound.confirm_compiled_faders(&changed, &controls.values);
        assert!(compound.resolve_dynamic(&deleted, 8, 8).is_err());
        undo.confirm_compiled_faders(&doc, &controls.values);
        let restored = undo.resolve_dynamic(&deleted, 8, 8).unwrap();
        assert_eq!(undo.graph().strips[index].level_db, -9.);
        assert_eq!(restored.controls(), owners.controls());
        assert!(restored.saved_delay_restored());
    }
}
