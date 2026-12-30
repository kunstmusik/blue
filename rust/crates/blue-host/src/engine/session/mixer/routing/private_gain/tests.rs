use super::*;
use blue_data::project::{
    BsbEdit, EffectEdit, MixerEdit, MixerTap, ProjectDocument, ProjectOperation,
};

#[test]
fn manual_gain_requires_a_confirmed_matching_owner_and_a_fresh_token_after_retirement() {
    let mut doc = super::super::super::tests::bound_gain_doc();
    let [_, room, master] = doc.mixer_snapshot().channels.try_into().unwrap();
    let remove = MixerEdit::RemoveSubchannel { target: room.id };
    doc.submit(ProjectOperation::Mixer(doc.mixer_patch(remove)))
        .unwrap();
    let remove = MixerEdit::RemoveEntry {
        target: master.post[0].id.clone(),
    };
    let removed = doc
        .submit(ProjectOperation::Mixer(doc.mixer_patch(remove)))
        .unwrap()
        .unwrap();
    let plan = doc.to_realtime_engine_plan().unwrap();
    let pass = doc.prepare_cold_mixer_routing(&plan).unwrap();
    let empty = pass.dynamic_owners().unwrap();
    let graphs = (&pass.graph, &pass.graph);
    let mut chain = EffectChain::startup(pass.initial());

    doc.replay(&removed.inverse).unwrap();
    let mut image = doc.live_mixer_routing_update(&pass).unwrap();
    let confirmed = image.resolve_dynamic(&empty, 256, 1024).unwrap();
    let rack = image.effect();
    let (binding, value) = confirmed.cold_manual_gain().unwrap();
    assert_eq!(value, 0.75);

    let processor = &rack.processors[0];
    for bad in [f64::NAN, f64::INFINITY, -0.01, 1.01] {
        assert!(
            validate(
                rack.processors.iter(),
                &[(&processor.key, std::slice::from_ref(binding), &[bad])],
                &confirmed,
                &pass.graph
            )
            .is_err()
        );
    }
    let mut wrong = pass.graph.clone();
    wrong.strips.last_mut().unwrap().role = 1;
    assert!(manual(&chain, rack, (&pass.graph, &wrong), &empty, &confirmed).is_err());
    assert!(chain.propose(rack.clone()).is_err());
    let refused = manual(&chain, rack, graphs, &empty, &confirmed).unwrap();
    assert_eq!(refused.definitions[0].initial_gains, [value]);
    assert_eq!(refused.tokens, [0]);
    chain.reserve(&refused);
    assert!(manual(&chain, rack, graphs, &confirmed, &confirmed).is_err());
    let fresh = manual(&chain, rack, graphs, &empty, &confirmed).unwrap();
    assert_eq!(fresh.tokens, [1]);
    let source = &fresh.definitions[0].source;
    assert!(source.contains("kTarget0 init i(gk_blueRustMixerGain_1)"));
    assert!(source.contains("gaBlueMixerColdOut1 = gaBlueMixerColdIn1 * aGain0"));
    assert!(source.contains("gaBlueMixerColdOut2 = gaBlueMixerColdIn2 * aGain0"));
    assert!(!source.contains("kTarget1"));
    chain.reserve(&fresh);
    chain.adopt(fresh);
    let handles = bind(Some(&confirmed), &chain);
    let handle = handles[0].clone();
    let slot = |active: &[ManualGainControl], owners, chain: &EffectChain, amount| {
        confirmed_slot(active, &handle, owners, chain, amount)
    };
    for amount in [0., 0.5, 1.] {
        assert_eq!(slot(&handles, Some(&confirmed), &chain, amount).unwrap(), 1);
    }
    let mut retained = chain.propose_routed(None).unwrap();
    restore_preview(&mut retained, &handles, &[]);
    assert!(retained.numeric.is_empty());
    restore_preview(&mut retained, &handles, &[(1, 0)]);
    assert_eq!(retained.numeric, [NumericWrite::gain(1, value)]);
    assert!(retained.batch().is_ok());
    retained.numeric.push(NumericWrite {
        slot: 1,
        ordinal: 1,
        value,
    });
    assert!(retained.batch().is_err());
    retained.numeric.clear();
    retained.next[0].processor.enabled = false;
    restore_preview(&mut retained, &handles, &[(1, 0)]);
    assert!(retained.numeric.is_empty());
    retained.next.clear();
    restore_preview(&mut retained, &handles, &[(1, 0)]);
    assert!(retained.numeric.is_empty());
    let clone = handle.clone();
    assert!(slot(&[clone], Some(&confirmed), &chain, 0.5).is_ok());
    let foreign = bind(Some(&confirmed), &chain);
    assert!(slot(&foreign, Some(&confirmed), &chain, 0.5).is_err());
    assert!(slot(&[], Some(&confirmed), &chain, 0.5).is_err());
    assert!(slot(&handles, Some(&empty), &chain, 0.5).is_err());
    for change in 0..6 {
        let mut bad = EffectChain {
            owners: chain.owners.clone(),
            ..EffectChain::default()
        };
        match change {
            0 => bad.owners[0].processor.enabled = false,
            1 => bad.owners[0].processor.key.push('x'),
            2 => bad.owners[0].processor.binding = None,
            3 => bad.owners[0].slot += 1,
            4 => bad.owners[0].numeric_ports = 0,
            _ => bad.owners.push(chain.owners[0].clone()),
        }
        assert!(slot(&handles, Some(&confirmed), &bad, 0.5).is_err());
    }
    assert!(chain.unchanged(&manual(&chain, rack, graphs, &confirmed, &confirmed).unwrap()));
    for change in 0..4 {
        let mut bad = rack.clone();
        match change {
            0 => bad.processors[0].key.push_str("-other"),
            1 => bad.processors[0].binding = None,
            2 => bad.processors[0].lanes[0].gain = 0.5,
            _ => bad.processors.push(processor.clone()),
        }
        assert!(manual(&chain, &bad, graphs, &confirmed, &confirmed).is_err());
    }
    assert_eq!(chain.owners[0].token(), 1);
    let mut bypassed = EffectChain {
        owners: chain.owners.clone(),
        ..EffectChain::default()
    };
    bypassed.owners[0].processor.enabled = false;
    let resumed = manual(&bypassed, rack, graphs, &confirmed, &confirmed).unwrap();
    assert_eq!(resumed.numeric, [NumericWrite::gain(1, value)]);
    let change = MixerEdit::EditEffect {
        target: processor.key.clone(),
        edits: vec![EffectEdit::Widget {
            edit: BsbEdit::SetValue {
                widget: "post-knob".into(),
                value: 0.25,
            },
        }],
    };
    let changed = doc
        .submit(ProjectOperation::Mixer(doc.mixer_patch(change)))
        .unwrap()
        .unwrap();
    let mut update = doc.live_mixer_routing_update(&pass).unwrap();
    let pending = update.resolve_dynamic(&confirmed, 256, 1024).unwrap();
    let mut write = manual(&chain, update.effect(), graphs, &confirmed, &pending).unwrap();
    assert!(slot(&handles, Some(&pending), &chain, 0.5).is_err());
    assert_eq!(write.numeric, [NumericWrite::gain(1, 0.25)]);
    restore_preview(&mut write, &handles, &[(1, 0)]);
    assert_eq!(write.numeric, [NumericWrite::gain(1, 0.25)]);
    assert!(!chain.unchanged(&write));
    assert!(write.definitions.is_empty());
    assert_eq!(confirmed.cold_manual_gain().unwrap().1, 0.75);
    doc.replay(&changed.inverse).unwrap();
    // The intervening widget edit branched history. The old redo no
    // longer authorizes removing this instance.
    let remove = MixerEdit::RemoveEntry {
        target: processor.key.clone(),
    };
    let undone = doc
        .submit(ProjectOperation::Mixer(doc.mixer_patch(remove)))
        .unwrap()
        .unwrap();
    let mut removal = doc.live_mixer_routing_update(&pass).unwrap();
    let retired = removal.resolve_dynamic(&confirmed, 256, 1024).unwrap();
    let remove = manual(&chain, removal.effect(), graphs, &confirmed, &retired).unwrap();
    assert!(remove.tokens.is_empty());
    chain.adopt(remove);
    doc.replay(&undone.inverse).unwrap();
    let mut restore = doc.live_mixer_routing_update(&pass).unwrap();
    let returned = restore.resolve_dynamic(&retired, 256, 1024).unwrap();
    let fresh = manual(&chain, restore.effect(), graphs, &retired, &returned).unwrap();
    assert_eq!(fresh.tokens, [2]);
    chain.next_slot = wire::MAX_SLOTS;
    assert!(matches!(
        manual(&chain, restore.effect(), graphs, &retired, &returned),
        Err(DeliveryError::Rejected(_))
    ));
}

fn edit(doc: &mut ProjectDocument, change: MixerEdit) {
    doc.submit(ProjectOperation::Mixer(doc.mixer_patch(change)))
        .unwrap()
        .unwrap();
}

fn set(doc: &mut ProjectDocument, key: &str, value: f64) {
    let widget = doc.effect_snapshot(key).unwrap().interface.widgets[1]
        .id
        .clone();
    edit(
        doc,
        MixerEdit::EditEffect {
            target: key.into(),
            edits: vec![EffectEdit::Widget {
                edit: BsbEdit::SetValue { widget, value },
            }],
        },
    );
}

fn bank(count: usize) -> (ProjectDocument, LiveMixerRoutingStartup) {
    let mut doc = super::super::super::tests::bound_gain_doc();
    let [_, room, master] = doc.mixer_snapshot().channels.try_into().unwrap();
    let target = master.post[0].id.clone();
    let effect = doc.copy_effect(&target).unwrap();
    edit(&mut doc, MixerEdit::RemoveSubchannel { target: room.id });
    edit(&mut doc, MixerEdit::RemoveEntry { target });
    let plan = doc.to_realtime_engine_plan().unwrap();
    let pass = doc.prepare_cold_mixer_routing(&plan).unwrap();
    for _ in 0..count {
        edit(
            &mut doc,
            MixerEdit::PasteEffect {
                channel: master.id.clone(),
                tap: MixerTap::Post,
                after: None,
                effect: effect.clone(),
            },
        );
    }
    (doc, pass)
}

fn propose_bank(
    doc: &ProjectDocument,
    pass: &LiveMixerRoutingStartup,
    chain: &EffectChain,
    old: &LiveMixerRoutingOwners,
) -> (LiveMixerRoutingOwners, EffectProposal) {
    let mut update = doc.live_mixer_routing_update(pass).unwrap();
    let owners = update.resolve_dynamic(old, 256, 1024).unwrap();
    let proposal = manual(
        chain,
        update.effect(),
        (&pass.graph, &pass.graph),
        old,
        &owners,
    )
    .unwrap();
    (owners, proposal)
}

#[test]
fn each_definition_initializes_its_own_slot_and_reordering_never_rebinds_a_port() {
    let (mut doc, pass) = bank(6);
    let empty = pass.dynamic_owners().unwrap();
    let mut chain = EffectChain::startup(pass.initial());
    let keys = doc.mixer_snapshot().channels.pop().unwrap().post;
    for (i, entry) in keys.iter().enumerate() {
        set(&mut doc, &entry.id, i as f64 / 8.);
    }
    let (installed, proposal) = propose_bank(&doc, &pass, &chain, &empty);
    assert_eq!(proposal.tokens, [0, 1, 2, 3, 4, 5]);
    assert_eq!(proposal.cold().len(), 6);
    for (i, cold) in proposal.cold().enumerate() {
        assert_eq!(cold.slot, i as u16);
        assert_eq!(cold.initial_gains, [i as f64 / 8.]);
        assert!(cold.source.contains(&wire::numeric_port(cold.slot, 0)));
    }
    chain.reserve(&proposal);
    chain.adopt(proposal);
    let active = bind(Some(&installed), &chain);
    assert_eq!(active.len(), 6);
    let (_, same) = propose_bank(&doc, &pass, &chain, &installed);
    assert!(chain.unchanged(&same));
    edit(
        &mut doc,
        MixerEdit::MoveEntry {
            target: keys[5].id.clone(),
            tap: MixerTap::Post,
            index: 0,
        },
    );
    set(&mut doc, &keys[0].id, 1.);
    set(&mut doc, &keys[5].id, 0.25);
    let (moved, mut proposal) = propose_bank(&doc, &pass, &chain, &installed);
    assert_eq!(proposal.tokens, [5, 0, 1, 2, 3, 4]);
    assert!(proposal.definitions.is_empty());
    restore_preview(&mut proposal, &active, &[(1, 0), (5, 0)]);
    assert_eq!(
        proposal.batch().unwrap().writes(),
        [
            NumericWrite::gain(5, 0.25),
            NumericWrite::gain(0, 1.),
            NumericWrite::gain(1, 0.125)
        ]
    );
    chain.adopt(proposal);
    let current = bind(Some(&moved), &chain);
    assert_eq!(current[0].owner(), keys[5].id);
    assert_eq!(
        confirmed_slot(&current, &current[0], Some(&moved), &chain, 0.5).unwrap(),
        5
    );
    assert!(confirmed_slot(&current, &active[5], Some(&moved), &chain, 0.5).is_err());
    let mut wrong = doc
        .live_mixer_routing_update(&pass)
        .unwrap()
        .effect()
        .clone();
    wrong.processors[0].binding = wrong.processors[1].binding.clone();
    assert!(manual(&chain, &wrong, (&pass.graph, &pass.graph), &moved, &moved).is_err());
}

#[test]
fn committing_a_sibling_restores_only_queued_ports_and_bypass_holds_only_its_own_scalar() {
    let (mut doc, pass) = bank(2);
    let mut chain = EffectChain::startup(pass.initial());
    let (pair, initial) = propose_bank(&doc, &pass, &chain, &pass.dynamic_owners().unwrap());
    chain.reserve(&initial);
    chain.adopt(initial);
    let handles = bind(Some(&pair), &chain);
    let a = handles[0].owner();
    let b = handles[1].owner();
    set(&mut doc, b, 0.5);
    let (changed, mut commit) = propose_bank(&doc, &pass, &chain, &pair);
    assert_eq!(commit.numeric, [NumericWrite::gain(1, 0.5)]);
    restore_preview(&mut commit, &handles, &[(0, 0)]);
    assert_eq!(
        commit.batch().unwrap().writes(),
        [NumericWrite::gain(1, 0.5), NumericWrite::gain(0, 0.75)]
    );
    chain.adopt(commit);
    let source = doc.mixer_snapshot().channels[0].id.clone();
    edit(
        &mut doc,
        MixerEdit::SetChannelGates {
            target: source,
            muted: Some(true),
            solo: None,
        },
    );
    let mut gate = doc.live_mixer_routing_gates(&pass).unwrap();
    assert!(gate.cold_manual_gains().is_empty());
    let gated = gate.resolve_dynamic(&changed, 256, 1024).unwrap();
    let mut retained = chain.propose_routed(None).unwrap();
    restore_preview(
        &mut retained,
        &bind(Some(&changed), &chain),
        &[(0, 0), (1, 0)],
    );
    assert_eq!(
        retained.batch().unwrap().writes(),
        [NumericWrite::gain(0, 0.75), NumericWrite::gain(1, 0.5)]
    );
    let toggle = |enabled| MixerEdit::SetEntryEnabled {
        target: a.into(),
        enabled,
    };
    edit(&mut doc, toggle(false));
    let (muted, mut bypass) = propose_bank(&doc, &pass, &chain, &gated);
    restore_preview(&mut bypass, &bind(Some(&gated), &chain), &[(0, 0), (1, 0)]);
    assert_eq!(bypass.numeric, [NumericWrite::gain(1, 0.5)]);
    chain.adopt(bypass);
    let controls = bind(Some(&muted), &chain);
    assert_eq!(controls.len(), 1);
    assert_eq!(controls[0].owner(), b);
    set(&mut doc, a, 0.25);
    set(&mut doc, b, 0.125);
    let mut update = doc.live_mixer_routing_update(&pass).unwrap();
    assert!(update.hold_bypassed_gain(&muted));
    let held = update.resolve_dynamic(&muted, 256, 1024).unwrap();
    let partial = manual(
        &chain,
        update.effect(),
        (&pass.graph, &pass.graph),
        &muted,
        &held,
    )
    .unwrap();
    assert_eq!(partial.numeric, [NumericWrite::gain(1, 0.125)]);
    chain.adopt(partial);
    edit(&mut doc, toggle(true));
    let (_, resume) = propose_bank(&doc, &pass, &chain, &held);
    assert_eq!(resume.tokens, [0, 1]);
    assert_eq!(resume.numeric, [NumericWrite::gain(0, 0.25)]);
}

#[test]
fn installing_too_many_gains_does_not_consume_slots_or_displace_an_existing_owner() {
    let (mut doc, pass) = bank(usize::from(wire::MAX_COLD_STAGES) + 1);
    let empty = pass.dynamic_owners().unwrap();
    let mut chain = EffectChain::startup(pass.initial());
    let mut image = doc.live_mixer_routing_update(&pass).unwrap();
    let all = image.resolve_dynamic(&empty, 256, 1024).unwrap();
    assert!(matches!(
        manual(
            &chain,
            image.effect(),
            (&pass.graph, &pass.graph),
            &empty,
            &all
        ),
        Err(DeliveryError::Rejected(_))
    ));
    assert_eq!(chain.next_slot, 0);
    let key = image.effect().processors[0].key.clone();
    edit(&mut doc, MixerEdit::RemoveEntry { target: key });
    let (original, install) = propose_bank(&doc, &pass, &chain, &empty);
    assert_eq!(
        install.definitions.len(),
        usize::from(wire::MAX_COLD_STAGES)
    );
    chain.reserve(&install);
    chain.adopt(install);
    let first = chain.owners[0].processor.key.clone();
    let second = chain.owners[1].processor.key.clone();
    edit(&mut doc, MixerEdit::RemoveEntry { target: first });
    edit(&mut doc, MixerEdit::DuplicateEffect { target: second });
    // Resolve from empty to challenge host validation independently of
    // the model's replacement guard against the installed image.
    let mut update = doc.live_mixer_routing_update(&pass).unwrap();
    let replaced = update.resolve_dynamic(&empty, 256, 1024).unwrap();
    assert!(matches!(
        manual(
            &chain,
            update.effect(),
            (&pass.graph, &pass.graph),
            &original,
            &replaced
        ),
        Err(DeliveryError::Unsupported)
    ));
    assert_eq!(chain.next_slot, u16::from(wire::MAX_COLD_STAGES));
    assert_eq!(
        bind(Some(&original), &chain).len(),
        usize::from(wire::MAX_COLD_STAGES)
    );
}

#[test]
fn stereo_installation_preserves_both_bindings_and_stages_only_affected_ports() {
    let mut doc = ProjectDocument::default();
    let xml = include_str!("../../../../../../../../fixtures/mixer-stereo-gain.blue");
    assert!(doc.load_xml(xml, "stereo.blue", "stereo").ok);
    let master = doc.mixer_snapshot().channels.pop().unwrap();
    let target = master.post[0].id.clone();
    let removed = doc
        .submit(ProjectOperation::Mixer(doc.mixer_patch(
            MixerEdit::RemoveEntry {
                target: target.clone(),
            },
        )))
        .unwrap()
        .unwrap();
    let plan = doc.to_realtime_engine_plan().unwrap();
    let pass = doc.prepare_cold_mixer_routing(&plan).unwrap();
    let mut chain = EffectChain::startup(pass.initial());
    doc.replay(&removed.inverse).unwrap();
    let (installed, install) = propose_bank(&doc, &pass, &chain, &pass.dynamic_owners().unwrap());
    assert_eq!(install.tokens, [0]);
    let [definition] = install.definitions.as_slice() else {
        panic!("expected one installed processor")
    };
    assert_eq!(definition.initial_gains, [0.75, 0.25]);
    for (ordinal, lane) in [(0, 1), (1, 2)] {
        assert!(definition.source.contains(&format!(
            "kTarget{ordinal} init i({})",
            wire::numeric_port(0, ordinal)
        )));
        assert!(definition.source.contains(&format!(
            "gaBlueMixerColdOut{lane} = gaBlueMixerColdIn{lane} * aGain{ordinal}"
        )));
    }
    chain.reserve(&install);
    chain.adopt(install);
    let controls = bind(Some(&installed), &chain);
    assert_eq!(controls.len(), 2);
    for (i, control) in controls.iter().enumerate() {
        assert_eq!(control.owner(), target);
        assert_eq!(control.0.ordinal, i as u16);
        assert_eq!(control.amount(), [0.75, 0.25][i]);
        assert_eq!(
            confirmed_slot(&controls, control, Some(&installed), &chain, 0.5).unwrap(),
            0
        );
    }
    let mut image = doc.live_mixer_routing_update(&pass).unwrap();
    image.resolve_dynamic(&installed, 256, 1024).unwrap();
    let processor = &image.effect().processors[0];
    let ports = processor.manual_bindings();
    for (bindings, values) in [
        (&ports[..1], &[0.75, 0.25][..]),
        (ports, &[0.75][..]),
        (ports, &[0.75, f64::NAN][..]),
    ] {
        assert!(
            validate(
                image.effect().processors.iter(),
                &[(&target, bindings, values)],
                &installed,
                &pass.graph
            )
            .is_err()
        );
    }
    let mut retained = chain.propose_routed(None).unwrap();
    let right = NumericWrite {
        slot: 0,
        ordinal: 1,
        value: 0.25,
    };
    restore_preview(&mut retained, &controls, &[(0, 1)]);
    assert_eq!(retained.batch().unwrap().writes(), [right]);
    set(&mut doc, &target, 0.5);
    let (changed, mut commit) = propose_bank(&doc, &pass, &chain, &installed);
    assert_eq!(commit.numeric, [NumericWrite::gain(0, 0.5)]);
    restore_preview(&mut commit, &controls, &[(0, 0), (0, 1)]);
    assert_eq!(
        commit.batch().unwrap().writes(),
        [NumericWrite::gain(0, 0.5), right]
    );
    assert!(commit.definitions.is_empty());
    chain.adopt(commit);
    let renewed = bind(Some(&changed), &chain);
    assert!(confirmed_slot(&renewed, &controls[1], Some(&changed), &chain, 0.5).is_err());
    let toggle = |enabled| MixerEdit::SetEntryEnabled {
        target: target.clone(),
        enabled,
    };
    edit(&mut doc, toggle(false));
    let (disabled, mut bypass) = propose_bank(&doc, &pass, &chain, &changed);
    restore_preview(&mut bypass, &renewed, &[(0, 0), (0, 1)]);
    assert!(bypass.numeric.is_empty());
    chain.adopt(bypass);
    assert!(bind(Some(&disabled), &chain).is_empty());
    edit(&mut doc, toggle(true));
    let (_, resume) = propose_bank(&doc, &pass, &chain, &disabled);
    assert_eq!(resume.tokens, [0]);
    assert_eq!(
        resume.batch().unwrap().writes(),
        [NumericWrite::gain(0, 0.5), right]
    );
}

#[test]
fn installed_gain_reorders_a_send_without_rebinding_or_reinstalling() {
    let mut doc = super::super::super::tests::bound_gain_doc();
    let [source, room, master] = doc.mixer_snapshot().channels.try_into().unwrap();
    let key = master.post[0].id.clone();
    let effect = doc.copy_effect(&key).unwrap();
    edit(&mut doc, MixerEdit::RemoveEntry { target: key });
    edit(
        &mut doc,
        MixerEdit::AddSend {
            channel: source.id.clone(),
            tap: MixerTap::Pre,
            destination: room.id,
        },
    );
    let plan = doc.to_realtime_engine_plan().unwrap();
    let pass = doc.prepare_cold_mixer_routing(&plan).unwrap();
    let empty = pass.dynamic_owners().unwrap();
    let mut chain = EffectChain::startup(pass.initial());
    edit(
        &mut doc,
        MixerEdit::PasteEffect {
            channel: master.id,
            tap: MixerTap::Post,
            after: None,
            effect,
        },
    );
    let (installed, install) = propose_bank(&doc, &pass, &chain, &empty);
    chain.reserve(&install);
    chain.adopt(install);
    let key = chain.owners[0].processor.key.clone();
    let token = chain.owners[0].token();
    let [send] = pass.graph.chains[0].as_slice() else {
        panic!("expected one source Send")
    };
    let mut prior = installed;
    for (change, row) in [
        (
            MixerEdit::MoveEntryTo {
                target: key.clone(),
                channel: source.id,
                tap: MixerTap::Pre,
                index: 0,
            },
            [token, *send],
        ),
        (
            MixerEdit::MoveEntry {
                target: key.clone(),
                tap: MixerTap::Pre,
                index: 2,
            },
            [*send, token],
        ),
    ] {
        edit(&mut doc, change);
        let mut image = doc.live_mixer_routing_update(&pass).unwrap();
        let next = image.resolve_dynamic(&prior, 256, 1024).unwrap();
        let graphs = (&pass.graph, image.graph());
        let proposal = manual(&chain, image.effect(), graphs, &prior, &next).unwrap();
        assert!(chain.unchanged(&proposal));
        assert!(proposal.definitions.is_empty());
        assert_eq!(
            prior.cold_manual_processors(),
            next.cold_manual_processors()
        );
        assert!(cold::sounding_order_changed(
            prior.cold_placements(),
            next.cold_placements(),
            &proposal
        ));
        assert!(!cold::sounding_order_changed(
            next.cold_placements(),
            next.cold_placements(),
            &proposal
        ));
        let rows = Layout::Ordered(next.cold_placements())
            .materialize(image.graph(), &proposal.next)
            .unwrap();
        assert_eq!(rows[0], row);
        assert!(rows[pass.post_site].is_empty());
        let mut bad = image.graph().clone();
        bad.strips[0].role = 1;
        assert!(manual(&chain, image.effect(), (&pass.graph, &bad), &prior, &next).is_err());
        if row[0] == *send {
            let mut short = image.graph().clone();
            short.chains[0].clear();
            assert!(manual(&chain, image.effect(), (&pass.graph, &short), &prior, &next).is_err());
            assert!(
                manual(
                    &chain,
                    image.effect(),
                    (&short, image.graph()),
                    &next,
                    &next
                )
                .is_err()
            );
        }
        chain.adopt(proposal);
        prior = next;
    }
}

#[test]
fn selector_uses_one_fixed_program_and_a_private_right_input_tap() {
    let old = gain_processor(21, &[0.25], None, Some(Selector::Old));
    let new = gain_processor(21, &[0.75], None, Some(Selector::New));
    assert_eq!(old.source, new.source);
    assert_eq!(old.initial_selector, Some(Selector::Old));
    assert_eq!(new.initial_selector, Some(Selector::New));
    assert!(
        old.source
            .contains("kTarget0 init i(gk_blueRustMixerGain_21)")
    );
    assert!(old.source.ends_with("kDiff strcmpk gS_blueRustMixerGain_21, \"new.wav\"\nkFile = (kDiff == 0 ? 0.5 : 1)\ngaBlueMixerColdOut1 = gaBlueMixerColdIn2 * aGain0 * kFile\ngaBlueMixerColdOut2 = gaBlueMixerColdIn2\n"));
    let chain = EffectChain::default();
    let write = EffectProposal {
        selectors: vec![(21, Selector::New)],
        ..EffectProposal::default()
    };
    assert!(!chain.unchanged(&write));
    assert!(write.batch().is_err());
}

fn paste_selector(doc: &mut ProjectDocument, xml: &str) {
    let mut study = ProjectDocument::default();
    assert!(study.load_xml(xml, "selector.blue", "donor").ok);
    let source = study.mixer_snapshot().channels.pop().unwrap().pre[0]
        .id
        .clone();
    let transfer = study.copy_effect(&source).unwrap();
    let master = doc.mixer_snapshot().channels.pop().unwrap().id;
    let effect = doc.detached_effect_transfer(&transfer.xml()).unwrap();
    edit(
        doc,
        MixerEdit::PasteEffect {
            channel: master,
            tap: MixerTap::Pre,
            after: None,
            effect,
        },
    );
}

#[test]
fn selector_slider_rejects_off_grid_values_at_staging_and_preview() {
    let (mut doc, pass) = bank(0);
    let mut chain = EffectChain::startup(pass.initial());
    let empty = pass.dynamic_owners().unwrap();
    paste_selector(
        &mut doc,
        include_str!("../../../../../../../../fixtures/live-selector-slider.blue"),
    );
    let (owners, install) = propose_bank(&doc, &pass, &chain, &empty);
    assert_eq!(install.definitions[0].initial_gains, [0.2]);
    chain.reserve(&install);
    chain.adopt(install);
    let processor = &chain.owners[0].processor;
    let validate_at = |value| {
        validate(
            std::iter::once(processor),
            &[(&processor.key, processor.manual_bindings(), &[value])],
            &owners,
            &pass.graph,
        )
    };
    assert!(validate_at(0.2).is_ok());
    assert!(matches!(validate_at(0.37), Err(DeliveryError::Unsupported)));
    let handles = bind(Some(&owners), &chain);
    let preview = |value| confirmed_slot(&handles, &handles[0], Some(&owners), &chain, value);
    assert!(matches!(preview(0.37), Err(DeliveryError::InvalidInput(_))));
    assert_eq!(preview(0.8).unwrap(), 0);
}

#[test]
fn selector_copies_keep_private_slots_and_labels_when_reordered() {
    let (mut doc, pass) = bank(0);
    let mut chain = EffectChain::startup(pass.initial());
    let empty = pass.dynamic_owners().unwrap();
    paste_selector(
        &mut doc,
        include_str!("../../../../../../../../fixtures/live-selector.blue"),
    );
    let (first, install) = propose_bank(&doc, &pass, &chain, &empty);
    assert_eq!(install.definitions[0].initial_selector, Some(Selector::Old));
    chain.reserve(&install);
    chain.adopt(install);
    let key = chain.owners[0].processor.key.clone();
    edit(
        &mut doc,
        MixerEdit::DuplicateEffect {
            target: key.clone(),
        },
    );
    let (both, duplicate) = propose_bank(&doc, &pass, &chain, &first);
    assert_eq!(duplicate.tokens, [0, 1]);
    assert_eq!(duplicate.definitions.len(), 1);
    assert_eq!(
        duplicate.definitions[0].initial_selector,
        Some(Selector::Old)
    );
    assert!(duplicate.definitions[0].source.contains(&Selector::port(1)));
    assert!(duplicate.selectors.is_empty());
    chain.reserve(&duplicate);
    chain.adopt(duplicate);
    let copy = chain.owners[1].processor.key.clone();
    let change = |doc: &mut ProjectDocument, target: &str, label: &str| {
        let widget = doc.effect_snapshot(target).unwrap().interface.widgets[2]
            .id
            .clone();
        edit(
            doc,
            MixerEdit::EditEffect {
                target: target.into(),
                edits: vec![EffectEdit::Widget {
                    edit: BsbEdit::SetText {
                        widget,
                        value: label.into(),
                    },
                }],
            },
        );
    };
    change(&mut doc, &key, "new.wav");
    let (edited, single) = propose_bank(&doc, &pass, &chain, &both);
    assert_eq!(single.selectors, [(0, Selector::New)]);
    chain.adopt(single);
    edit(
        &mut doc,
        MixerEdit::MoveEntry {
            target: copy.clone(),
            tap: MixerTap::Pre,
            index: 0,
        },
    );
    let (moved, reorder) = propose_bank(&doc, &pass, &chain, &edited);
    assert_eq!(reorder.tokens, [1, 0]);
    assert!(reorder.selectors.is_empty());
    assert!(reorder.definitions.is_empty());
    chain.adopt(reorder);
    change(&mut doc, &copy, "new.wav");
    change(&mut doc, &key, "old.wav");
    let (_, mut both_changed) = propose_bank(&doc, &pass, &chain, &moved);
    assert_eq!(
        both_changed.selectors,
        [(1, Selector::New), (0, Selector::Old)]
    );
    assert!(both_changed.batch().is_ok());
    both_changed.next[1].processor.binding = None;
    assert!(both_changed.batch().is_err());
}

#[test]
fn installed_numeric_ports_follow_physical_rows_before_master_and_reject_stale_slots() {
    let (mut doc, pass) = bank(1);
    let mut chain = EffectChain::startup(pass.initial());
    let (mut prior, install) = propose_bank(&doc, &pass, &chain, &pass.dynamic_owners().unwrap());
    chain.reserve(&install);
    chain.adopt(install);
    let key = chain.owners[0].processor.key.clone();
    let token = chain.owners[0].token();
    let mut graph = pass.graph.clone();
    edit(&mut doc, MixerEdit::AddSubchannel {});
    let [source, room, master] = doc.mixer_snapshot().channels.try_into().unwrap();
    for (channel, tap, ordinal, offset) in [
        (room.id.clone(), MixerTap::Pre, 1, 0),
        (source.id, MixerTap::Post, 0, 1),
        (room.id, MixerTap::Post, 1, 1),
        (master.id, MixerTap::Pre, 2, 0),
    ] {
        edit(
            &mut doc,
            MixerEdit::MoveEntryTo {
                target: key.clone(),
                channel,
                tap,
                index: 0,
            },
        );
        let mut image = doc.live_mixer_routing_update(&pass).unwrap();
        let next = image.resolve_dynamic(&prior, 256, 1024).unwrap();
        let proposed = image.graph();
        assert!(proposed.strips[1].slot > proposed.strips[2].slot);
        assert_eq!(proposed.strips[2].role, 2);
        let site = usize::from(proposed.strips[ordinal].slot) * 2 + offset;
        let attempt =
            |candidate| manual(&chain, image.effect(), (&graph, candidate), &prior, &next);
        let mut bad = proposed.clone();
        bad.strips[1].incarnation += 1;
        assert!(attempt(&bad).is_err());
        let mut missing = proposed.clone();
        missing.strips.remove(1);
        assert!(attempt(&missing).is_err());
        let mut reordered = proposed.clone();
        reordered.strips.swap(1, 2);
        assert!(attempt(&reordered).is_err());
        let proposal = attempt(proposed).unwrap();
        assert!(chain.unchanged(&proposal));
        assert_eq!(
            next.cold_manual_processors(),
            prior.cold_manual_processors()
        );
        let rows = Layout::Ordered(next.cold_placements())
            .materialize(proposed, &proposal.next)
            .unwrap();
        assert_eq!(rows[site], [token]);
        assert_eq!(rows.iter().flatten().count(), 1);
        chain.adopt(proposal);
        graph = proposed.clone();
        prior = next;
    }
}
