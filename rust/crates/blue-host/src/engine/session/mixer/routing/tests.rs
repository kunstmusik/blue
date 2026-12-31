use super::*;

#[test]
fn cutoff_requires_ordered_receipts_and_fresh_capacity_before_adoption() {
    use blue_data::project::{EffectEdit, MixerEdit, ProjectDocument, ProjectOperation};

    let mut doc = ProjectDocument::default();
    let xml = include_str!("../../../../../../../fixtures/live-private-filter.blue");
    assert!(doc.load_xml(xml, "study.blue", "filter").ok);
    let target = doc.mixer_snapshot().channels.last().unwrap().post[0]
        .id
        .clone();
    let remove = MixerEdit::RemoveEntry {
        target: target.clone(),
    };
    let removed = doc
        .submit(ProjectOperation::Mixer(doc.mixer_patch(remove)))
        .unwrap()
        .unwrap();
    let plan = doc.to_realtime_engine_plan().unwrap();
    let pass = doc.prepare_cold_mixer_routing(&plan).unwrap();
    let initial = pass.dynamic_owners().unwrap();
    doc.replay(&removed.inverse).unwrap();
    let mut first = doc.live_mixer_routing_update(&pass).unwrap();
    let installed = first.resolve_dynamic(&initial, 256, 1024).unwrap();
    let mut chain = EffectChain {
        delay_layout: Some((44100, 64)),
        ..EffectChain::default()
    };
    let paste = chain.propose(first.effect().clone()).unwrap();
    chain.reserve(&paste);
    chain.adopt(paste);

    let change = MixerEdit::EditEffect {
        target,
        edits: vec![EffectEdit::Definition {
            name: "Post filter".into(),
            inputs: 2,
            outputs: 2,
            modern: false,
            code: "aout1 BlueLibraryFixtureFilter ain1, 1600\naout2 = ain2".into(),
            comments: String::new(),
        }],
    };
    doc.submit(ProjectOperation::Mixer(doc.mixer_patch(change)))
        .unwrap()
        .unwrap();
    let mut candidate = doc.live_mixer_routing_update(&pass).unwrap();
    let next = candidate.resolve_dynamic(&installed, 256, 1024).unwrap();
    let rack = candidate.effect();
    assert!(chain.propose(rack.clone()).is_err());
    let replacement = Replacement::classify(Some((&installed, &next)), &chain, Some(rack));
    assert!(replacement == Replacement::FilterCutoff);
    let mut capacity = RackCapacity::default();
    let (cancelled, _) = capacity
        .prepare(&chain, Some(rack), replacement, false, 3)
        .unwrap();
    chain.reserve(&cancelled);
    assert_eq!(cancelled.tokens, [1]);
    assert_eq!(chain.owners[0].token(), 0);
    let (retry, retained) = capacity
        .prepare(&chain, Some(rack), replacement, false, 4)
        .unwrap();
    assert!(!retained);
    assert_eq!(retry.tokens, [2]);
    assert!(
        retry.definitions[0]
            .source
            .contains("butterlp gaBlueMixerColdIn1, 1600\n")
    );
    let movement = |sites: &[cold::Placement]| {
        cold::validate_movement(
            candidate.graph(),
            installed.cold_placements(),
            sites,
            replacement,
            Some(rack),
            &chain,
            &retry,
        )
    };
    assert!(!movement(next.cold_placements()).unwrap());
    let mut moved = next.cold_placements().to_vec();
    moved[0].1 -= 1;
    assert!(movement(&moved).is_err());
    chain.next_slot = wire::MAX_SLOTS;
    assert!(matches!(
        capacity.prepare(&chain, Some(rack), replacement, false, 5),
        Err(DeliveryError::Rejected(_))
    ));
    assert_eq!(chain.owners[0].processor, first.effect().processors[0]);
    assert_eq!(chain.owners[0].token(), 0);
}

#[test]
fn indexed_rows_preserve_disabled_ordinals_and_validate_each_site_and_offset() {
    let mut doc = blue_data::project::ProjectDocument::default();
    let xml = include_str!("../../../../../../../fixtures/live-delay.blue");
    assert!(doc.load_xml(xml, "study.blue", "live-delay").ok);
    let plan = doc.to_realtime_engine_plan().unwrap();
    let startup = doc.prepare_live_mixer_startup(&plan).unwrap();
    let mut rack = startup.initial().clone();
    rack.processors.truncate(3);
    rack.processors[1].enabled = false;
    let keys: Vec<_> = rack.processors.iter().map(|p| p.key.clone()).collect();
    let chain = EffectChain::startup(&rack);
    let graph = saved_delay_graph();
    let mut positions = [
        (keys[0].clone(), 1, 0),
        (keys[1].clone(), 1, 1),
        (keys[2].clone(), 1, 1),
    ];
    assert!(cold::valid_order(&positions, &rack));
    let rows = Layout::Ordered(&positions)
        .materialize(&graph, &chain.owners)
        .unwrap();
    assert_eq!(rows[1], [0, 1024, 2]);
    positions.swap(0, 2);
    assert!(!cold::valid_order(&positions, &rack));
    assert!(
        Layout::Ordered(&positions)
            .materialize(&graph, &chain.owners)
            .is_err()
    );
    positions.swap(0, 2);
    positions[1].2 = 2;
    assert!(
        Layout::Ordered(&positions)
            .materialize(&graph, &chain.owners)
            .is_err()
    );
    positions[1].2 = 1;
    positions[1].1 = 511;
    assert!(
        Layout::Ordered(&positions)
            .materialize(&graph, &chain.owners)
            .is_err()
    );
}

#[test]
fn master_bypass_preserves_transfer_authority_but_undo_after_retirement_cannot_revive_it() {
    let mut doc = blue_data::project::ProjectDocument::default();
    let xml = include_str!("../../../../../../../fixtures/live-delay.blue");
    assert!(doc.load_xml(xml, "study.blue", "live-delay").ok);
    let plan = doc.to_realtime_engine_plan().unwrap();
    let startup = doc.prepare_live_mixer_startup(&plan).unwrap();
    let mut initial = startup.initial().clone();
    initial.processors.truncate(1);
    let mut chain = EffectChain::startup(&initial);
    chain.delay_layout = startup.cold_delay_layout();
    let mut off = initial.clone();
    off.processors[0].enabled = false;
    let bypass = chain.propose(off).unwrap();
    assert_eq!(bypass.tokens, [wire::BYPASS]);
    chain.adopt(bypass);
    assert!(installed_warm(&chain, &initial));
    let restore = chain.propose(initial.clone()).unwrap();
    assert_eq!(restore.tokens, [0]);
    chain.adopt(restore);
    assert!(installed_warm(&chain, &initial));
    let removal = chain.propose(LiveMixerCandidate::default()).unwrap();
    chain.adopt(removal);
    assert!(!installed_warm(&chain, &initial));
    let undo = chain.propose(initial.clone()).unwrap();
    assert_eq!(undo.tokens, [1]);
    assert_eq!(undo.cold().len(), 1);
    chain.reserve(&undo);
    chain.adopt(undo);
    assert!(!installed_warm(&chain, &initial));
}

#[test]
fn a_retired_delay_cannot_reuse_the_warm_or_an_abandoned_cold_token() {
    use DelayOwner::{Absent, Original, Restored};
    let mut doc = blue_data::project::ProjectDocument::default();
    let xml = include_str!("../../../../../../../fixtures/live-delay.blue");
    assert!(doc.load_xml(xml, "study.blue", "saved-delay").ok);
    let plan = doc.to_realtime_engine_plan().unwrap();
    let startup = doc.prepare_live_mixer_startup(&plan).unwrap();
    let mut initial = startup.initial().clone();
    initial.processors.truncate(1);
    let mut chain = EffectChain::startup(&initial);
    chain.delay_layout = startup.cold_delay_layout();
    assert!(Original.matches(&chain.owners, &initial));
    assert!(!Restored.matches(&chain.owners, &initial));
    assert!(!Original.permits(Restored));
    assert!(!Absent.permits(Original));
    let mut other = initial.clone();
    other.processors[0].key.push('x');
    assert!(!Restored.accepts(&other, &initial));
    let mut disabled = initial.clone();
    disabled.processors[0].enabled = false;
    assert!(!Restored.accepts(&disabled, &initial));
    let removal = chain.propose(LiveMixerCandidate::default()).unwrap();
    assert!(Absent.matches(&removal.next, &initial));
    let graph = saved_delay_graph();
    assert_eq!(
        Layout::Rack(2).materialize(&graph, &removal.next).unwrap(),
        graph.chains
    );
    chain.adopt(removal);
    let refused = chain.propose(initial.clone()).unwrap();
    chain.reserve(&refused);
    assert!(Absent.matches(&chain.owners, &initial));
    let retry = chain.propose(initial.clone()).unwrap();
    assert_eq!(refused.tokens, [1]);
    assert_eq!(retry.tokens, [2]);
    assert!(Restored.matches(&retry.next, &initial));
    assert!(!Original.matches(&retry.next, &initial));
    assert!(!Restored.permits(Original));
    chain.reserve(&retry);
    chain.adopt(retry);
    let moved = chain.propose(initial.clone()).unwrap();
    assert!(chain.unchanged(&moved));
    assert_eq!(moved.tokens, [2]);
    for site in [2, 5] {
        let rows = Layout::Rack(site).materialize(&graph, &moved.next).unwrap();
        assert_eq!(rows[site], [2]);
        assert_eq!(rows.iter().flatten().count(), 2);
        assert_eq!(rows[1], [1024]);
    }
    assert!(moved.definitions.is_empty());
    chain.adopt(moved);
    let off = chain.propose(LiveMixerCandidate::default()).unwrap();
    chain.adopt(off);
    let fresh = chain.propose(initial).unwrap();
    assert_eq!(fresh.tokens, [3]);
    assert_eq!(fresh.definitions.len(), 1);
}

fn delay_owner(slot: u16, enabled: bool) -> super::super::Owner {
    let mut doc = blue_data::project::ProjectDocument::default();
    let xml = include_str!("../../../../../../../fixtures/live-delay.blue");
    assert!(doc.load_xml(xml, "study.blue", "delay-owner").ok);
    let mut processor = doc.live_master_rack().unwrap().processors.remove(0);
    processor.enabled = enabled;
    super::super::Owner {
        slot,
        processor,
        numeric_ports: 0,
    }
}

#[test]
fn ordered_rows_resolve_keys_to_actual_tokens_and_reject_aliases() {
    let mut graph = saved_delay_graph();
    graph.sends[0].enabled = false;
    graph.sends[0].gate = 0.;
    graph.strips[1].slot = 7;
    graph.sends[0].destination = 7;
    assert!(graph.valid_dynamic_layout());
    let first = delay_owner(5, false);
    let mut second = delay_owner(8, true);
    second.processor.key.push('x');
    let mut owners = [second, first];
    let a = owners[1].processor.key.clone();
    let b = owners[0].processor.key.clone();
    let tied = [(a.clone(), 1, 1), (b.clone(), 1, 1)];
    let rows = Layout::Ordered(&tied).materialize(&graph, &owners).unwrap();
    assert_eq!(rows[1], [1024, wire::BYPASS | 5, 8]);
    let moved = [(a.clone(), 14, 0), (b.clone(), 5, 0)];
    let rows = Layout::Ordered(&moved)
        .materialize(&graph, &owners)
        .unwrap();
    assert_eq!(rows[1], [1024]);
    assert_eq!(rows[14], [wire::BYPASS | 5]);
    assert_eq!(rows[5], [8]); // terminal Master precedes the new physical slot
    assert!(Layout::Rack(1).materialize(&graph, &[]).is_err());
    assert!(
        Layout::Ordered(&moved[..1])
            .materialize(&graph, &owners)
            .is_err()
    );
    let duplicate = [(a.clone(), 1, 0), (a, 1, 1)];
    assert!(
        Layout::Ordered(&duplicate)
            .materialize(&graph, &owners[1..])
            .is_err()
    );
    owners[0].slot = 5;
    assert!(Layout::Ordered(&tied).materialize(&graph, &owners).is_err());
    owners[0].slot = wire::SEND_OFFSET;
    assert!(Layout::Ordered(&tied).materialize(&graph, &owners).is_err());
}

#[test]
fn warm_delay_splices_once_into_sparse_rows_without_consuming_a_send() {
    let mut graph = LiveMixerRoutingGraph {
        ingress_epoch: 1,
        strips: vec![LiveMixerRouteStrip {
            slot: 7,
            role: 1,
            output: 1,
            incarnation: 4,
            level_db: 0.,
            pan: 0.,
            gate: 1.,
        }],
        sends: vec![],
        chains: vec![vec![]; 512],
    };
    graph.chains[14] = vec![1026, 1024];
    graph.chains[15] = vec![1025];
    let mut owners = [delay_owner(0, true)];
    for (site, offset, expected) in [
        (14, 0, vec![0, 1026, 1024]),
        (14, 1, vec![1026, 0, 1024]),
        (14, 2, vec![1026, 1024, 0]),
        (15, 1, vec![1025, 0]),
    ] {
        let observed = Layout::Warm(site, offset)
            .materialize(&graph, &owners)
            .unwrap();
        assert_eq!(observed[site], expected);
        assert_eq!(observed.iter().flatten().filter(|&&v| v == 0).count(), 1);
    }
    assert_eq!(graph.chains[14], [1026, 1024]);
    for (site, offset) in [(4, 0), (512, 0), (14, 3)] {
        assert!(
            Layout::Warm(site, offset)
                .materialize(&graph, &owners)
                .is_err()
        );
    }
    owners[0].processor.enabled = false;
    let disabled = Layout::Warm(14, 1).materialize(&graph, &owners).unwrap();
    assert_eq!(disabled[14], [1026, wire::BYPASS, 1024]);
    assert!(Layout::Warm(14, 0).materialize(&graph, &[]).is_err());
    assert!(
        Layout::Warm(14, 0)
            .materialize(&graph, &[delay_owner(0, true), delay_owner(1, true)])
            .is_err()
    );
    owners[0].slot = 1;
    for enabled in [false, true] {
        owners[0].processor.enabled = enabled;
        assert!(Layout::Warm(14, 0).materialize(&graph, &owners).is_err());
    }
    owners[0].slot = 0;
    graph.chains[14].push(0);
    assert!(Layout::Warm(14, 0).materialize(&graph, &owners).is_err());
}

fn saved_delay_graph() -> LiveMixerRoutingGraph {
    let strip = |slot, role, output| LiveMixerRouteStrip {
        slot,
        role,
        output,
        incarnation: 1,
        level_db: 0.,
        pan: 0.,
        gate: 1.,
    };
    let mut graph = LiveMixerRoutingGraph {
        ingress_epoch: 1,
        strips: vec![strip(0, 0, 2), strip(1, 1, 2), strip(2, 2, u16::MAX)],
        sends: vec![LiveMixerRouteSend {
            token: 1024,
            destination: 1,
            incarnation: 1,
            enabled: true,
            amount: 0.5,
            gate: 1.,
        }],
        chains: vec![vec![]; 512],
    };
    graph.chains[1].push(1024);
    assert!(graph.valid_fixed_layout());
    graph
}

#[test]
fn ordered_retirement_checks_survivors_and_restores_only_fresh_enabled_tokens() {
    let mut doc = blue_data::project::ProjectDocument::default();
    let xml = include_str!("../../../../../../../fixtures/live-delay.blue");
    assert!(doc.load_xml(xml, "study.blue", "ordered").ok);
    let plan = doc.to_realtime_engine_plan().unwrap();
    let startup = doc.prepare_live_mixer_startup(&plan).unwrap();
    let mut rack = startup.initial().clone();
    let mut initial = rack.clone();
    initial.processors.truncate(2);
    let mut chain = EffectChain::startup(&initial);
    chain.delay_layout = startup.cold_delay_layout();
    rack.processors[1].enabled = false;
    let installed = chain.propose(rack.clone()).unwrap();
    assert_eq!(installed.tokens, [0, wire::BYPASS | 1, 2]);
    chain.reserve(&installed);
    chain.adopt(installed);
    assert_eq!(transition::cold_count(&chain.owners, 2), 1);

    let full = saved_delay_graph();
    let mut reduced = full.clone();
    let witness = reduced.strips.remove(1);
    reduced.sends[0].destination = 2;
    let mut survivor = rack.clone();
    survivor.processors.truncate(1);
    let positions = [
        (rack.processors[0].key.clone(), 1, 1),
        (rack.processors[1].key.clone(), 2, 0),
        (rack.processors[2].key.clone(), 2, 0),
    ];
    let remove = |graph: &LiveMixerRoutingGraph,
                  kept: &[cold::Placement],
                  candidate: &LiveMixerCandidate| {
        transition::Ordered::Remove(witness).validate(
            &full,
            (&full, &[false; 3], &positions),
            (graph, &[false; 2], kept),
            &chain,
            candidate,
        )
    };
    remove(&reduced, &positions[..1], &survivor).unwrap();
    let mut wrong = reduced.clone();
    wrong.sends[0].amount = 0.25;
    assert!(remove(&wrong, &positions[..1], &survivor).is_err());
    let mut moved = positions[0].clone();
    moved.2 = 0;
    assert!(remove(&reduced, &[moved], &survivor).is_err());
    let mut switched = survivor.clone();
    switched.processors[0].enabled = false;
    assert!(remove(&reduced, &positions[..1], &switched).is_err());

    let cut = chain.propose(survivor).unwrap();
    assert_eq!(cut.tokens, [0]);
    chain.adopt(cut);
    let restore = |graph| {
        transition::Ordered::Restore(witness).validate(
            &full,
            (&reduced, &[false; 2], &positions[..1]),
            (graph, &[false; 3], &positions),
            &chain,
            &rack,
        )
    };
    assert!(restore(&full).is_err());
    let mut fresh = full.clone();
    fresh.strips[1].incarnation += 1;
    restore(&fresh).unwrap();

    let mut capacity = RackCapacity::default();
    let (undo, retained) = capacity
        .prepare(&chain, Some(&rack), Replacement::Ordinary, true, 4)
        .unwrap();
    assert!(!retained);
    assert_eq!(undo.tokens, [0, 3]);
    let rows = Layout::Ordered(&positions)
        .materialize(&fresh, &undo.next)
        .unwrap();
    assert_eq!(rows[2], [3]);
    let cold = transition::cold_count(&undo.next, initial.processors.len());
    assert_eq!(cold, 1);
    let recover = |owned, frame| {
        recover_snapshot(
            &fresh,
            &rows,
            &fresh,
            rows.clone(),
            ColdEvidence::Settled(cold),
            owned,
            frame,
        )
    };
    let (applied, completed_frame) = recover(Some(1), 6464).unwrap();
    // An exact recovered receipt and an ordinary Applied reply share
    // the same lower bound, including the block observed at preflight.
    validate_adoption(applied, 6336, 64).unwrap();
    for completed in [6400, 6464] {
        assert!(matches!(
            validate_adoption(applied, completed, 64),
            Err(DeliveryError::Unresolved(_))
        ));
    }
    assert!(recover(Some(0), 6464).is_none());
    assert!(recover(Some(2), 6464).is_none());
    assert!(recover(Some(1), 6465).is_none());
    assert!(recover(None, 6464).is_none());
    let next = wire::Applied {
        frame: 6464,
        ..applied
    };
    assert!(validate_adoption(next, completed_frame, 64).is_err());
    validate_adoption(
        wire::Applied {
            frame: 6528,
            ..next
        },
        completed_frame,
        64,
    )
    .unwrap();
    let mut bypassed = undo.next.clone();
    bypassed[1].processor.enabled = false;
    assert_eq!(
        transition::cold_count(&bypassed, initial.processors.len()),
        1
    );
    chain.reserve(&undo);
    // A failed reservation cannot claim the prior delay or startup gain.
    assert_eq!(chain.propose_routed(None).unwrap().tokens, [0]);
    let undo = chain.propose(rack.clone()).unwrap();
    assert_eq!(undo.tokens, [0, 4]);
    chain.reserve(&undo);
    chain.adopt(undo);
    rack.processors[1].enabled = true;
    let enable = chain.propose(rack).unwrap();
    assert_eq!(enable.tokens, [0, 5, 4]);
    assert_eq!(enable.cold().len(), 1);
}

#[test]
fn retirement_requires_the_exact_surviving_owners_and_a_fresh_restoration() {
    let mut full = saved_delay_graph();
    full.strips[1].slot = 7;
    full.sends[0].destination = 7;
    let mut reduced = full.clone();
    let retired = reduced.strips.remove(1);
    reduced.sends[0].destination = 2;
    let compare = |next: &LiveMixerRoutingGraph| {
        transition::retiring_strip(14, (&full, &[false; 3]), (next, &[false; 2]))
    };
    assert_eq!(compare(&reduced).unwrap(), retired);
    let mut wrong = reduced.clone();
    wrong.sends[0].amount += 0.125;
    assert!(compare(&wrong).is_err());
    assert!(transition::same_routes(&reduced, &wrong));
    wrong.sends[0].incarnation += 1;
    assert!(!transition::same_routes(&reduced, &wrong));
    let mut wrong = reduced.clone();
    wrong.strips[0].incarnation += 1;
    assert!(compare(&wrong).is_err());
    assert!(!transition::same_routes(&reduced, &wrong));
    let mut wrong = reduced.clone();
    wrong.chains.swap(0, 1);
    assert!(compare(&wrong).is_err());
    let mut wrong = reduced.clone();
    wrong.strips[0].gate = 0.;
    assert!(compare(&wrong).is_err());
    assert!(transition::same_routes(&reduced, &wrong));
    assert!(!transition::restores(retired, retired));
    let fresh = LiveMixerRouteStrip {
        incarnation: 3,
        ..retired
    };
    assert!(transition::restores(retired, fresh));
    assert!(!transition::restores(fresh, retired));
    assert!(!transition::restores(
        retired,
        LiveMixerRouteStrip { slot: 6, ..fresh }
    ));
    let owner = [delay_owner(5, true)];
    assert_eq!(
        Layout::dedicated(None)
            .unwrap()
            .materialize(&reduced, &[])
            .unwrap(),
        reduced.chains
    );
    assert!(
        Layout::dedicated(None)
            .unwrap()
            .materialize(&reduced, &owner)
            .is_err()
    );
    assert_eq!(
        Layout::dedicated(Some((14, 0)))
            .unwrap()
            .materialize(&full, &owner)
            .unwrap()[14],
        [5]
    );
    assert!(
        Layout::dedicated(Some((14, 0)))
            .unwrap()
            .materialize(&reduced, &[])
            .is_err()
    );
}

#[test]
fn closure_changes_only_one_installed_send_switch_and_gate() {
    let current = saved_delay_graph();
    let mut next = current.clone();
    assert_eq!(closed_send(&current, &next), None);
    next.sends[0].enabled = false;
    assert_eq!(closed_send(&current, &next), None);
    next.sends[0].gate = 0.;
    assert_eq!(closed_send(&current, &next), Some(1024));
    assert_eq!(closed_send(&next, &current), None);
    let rejected = |mutate: fn(&mut LiveMixerRoutingGraph)| {
        let mut invalid = next.clone();
        mutate(&mut invalid);
        assert_eq!(closed_send(&current, &invalid), None);
    };
    rejected(|g| g.sends[0].amount = 0.75);
    rejected(|g| g.sends[0].destination = 2);
    rejected(|g| g.sends[0].incarnation += 1);
    rejected(|g| g.chains.swap(0, 1));
    rejected(|g| g.strips[0].gate = 0.);
    rejected(|g| g.sends.push(g.sends[0]));
    let mut both = current.clone();
    both.sends.push(LiveMixerRouteSend {
        token: 1025,
        ..current.sends[0]
    });
    both.chains[1].push(1025);
    let mut two = both.clone();
    for send in &mut two.sends {
        send.enabled = false;
        send.gate = 0.;
    }
    assert_eq!(closed_send(&both, &two), None);
}

#[test]
fn a_saved_delay_admits_only_a_parallel_source_send_to_a_fresh_subchannel() {
    let start = saved_delay_graph();
    let accepts = |graph: &LiveMixerRoutingGraph| {
        assert!(graph.valid_dynamic_layout());
        preserves_saved_delay(&start, graph, start.strips[1].incarnation)
    };
    let mut next = start.clone();
    next.strips.insert(
        2,
        LiveMixerRouteStrip {
            slot: 7,
            incarnation: 2,
            ..start.strips[1]
        },
    );
    assert!(accepts(&next));
    next.sends.insert(
        0,
        LiveMixerRouteSend {
            token: 1027,
            destination: 7,
            incarnation: 3,
            ..start.sends[0]
        },
    );
    next.chains[0].push(1027);
    assert!(accepts(&next));
    next.sends[1].destination = 2;
    assert!(accepts(&next));
    next.chains[0].clear();
    next.chains[1].push(1027);
    assert!(accepts(&next));
    let rejects = |edit: fn(&mut LiveMixerRoutingGraph)| {
        let mut wrong = next.clone();
        edit(&mut wrong);
        assert!(!accepts(&wrong));
    };
    for i in 0..next.strips.len() {
        let mut wrong = next.clone();
        wrong.strips[i].incarnation = 1 + u64::from(i != 2);
        assert!(!accepts(&wrong));
    }
    rejects(|g| g.strips[0].output = 7);
    rejects(|g| g.strips[2].output = 1);
    rejects(|g| g.strips[2].pan = 0.5);
    rejects(|g| g.sends[1].destination = 7);
    rejects(|g| g.sends[1].incarnation = 4);
    rejects(|g| g.sends[0].destination = 1);
    rejects(|g| g.chains[1].reverse());
    rejects(|g| g.chains.swap(0, 1));
    rejects(|g| {
        g.chains[1].pop();
        g.chains[2].push(1027);
    });
    rejects(|g| {
        g.sends.push(LiveMixerRouteSend {
            token: 1028,
            incarnation: 4,
            ..g.sends[0]
        });
        g.chains[0].push(1028);
    });
}

fn recover_snapshot(
    desired: &LiveMixerRoutingGraph,
    expected: &[Vec<u16>],
    actual: &LiveMixerRoutingGraph,
    chains: Vec<Vec<u16>>,
    cold: ColdEvidence,
    settled_cold: Option<u16>,
    frame: u64,
) -> Option<(wire::Applied, u64)> {
    let (fence, observed) = observed_snapshot(actual, chains, settled_cold, frame);
    exact_snapshot(observed, &fence, desired, 48000, 64, expected, cold)
}

fn observed_snapshot(
    actual: &LiveMixerRoutingGraph,
    chains: Vec<Vec<u16>>,
    settled_cold: Option<u16>,
    frame: u64,
) -> (wire::Fence<'static>, Status<'static>) {
    let fence = wire::Fence {
        document: "delay",
        generation: 7,
        request: 2,
        base: 0,
        desired: 4,
    };
    let observed = Status {
        epoch: 1,
        limits: Limits {
            entries: 2048,
            strips: 256,
            sends: 1024,
        },
        mixer: wire::Status {
            max_entries: 2048,
            ready: true,
            cold: true,
            scoped_controls: false,
            generation: 7,
            audible: 1,
            snapshot: Some(wire::Snapshot {
                frame,
                cold: wire::ColdStatus {
                    owned: settled_cold.unwrap_or(0),
                    draining: u16::from(settled_cold.is_none()),
                    reserved: 0,
                },
                rate: 48000,
                document: "delay",
                chains,
                applied: wire::Applied {
                    request: 2,
                    desired: 4,
                    frame: 6400,
                    order: 0,
                },
            }),
        },
        strips: actual.strips.clone(),
        sends: actual.sends.clone(),
    };
    (fence, observed)
}

#[test]
fn recovering_two_selector_owners_requires_the_exact_applied_request_and_scoped_bank() {
    let graph = saved_delay_graph();
    let mut rows = graph.chains.clone();
    rows[4] = vec![13, 14]; // Independent Master Pre slots in order.
    let recovered = |alter: fn(&mut wire::Status<'_>)| {
        let (fence, mut observed) = observed_snapshot(&graph, rows.clone(), Some(2), 6464);
        observed.mixer.scoped_controls = true;
        alter(&mut observed.mixer);
        exact_snapshot(
            observed,
            &fence,
            &graph,
            48000,
            64,
            &rows,
            ColdEvidence::ScopedGain(2),
        )
        .is_some()
    };
    assert!(recovered(|_| {}));
    assert!(!recovered(|status| status.scoped_controls = false));
    assert!(!recovered(|status| status
        .snapshot
        .as_mut()
        .unwrap()
        .chains[4]
        .reverse()));
    assert!(!recovered(|status| status
        .snapshot
        .as_mut()
        .unwrap()
        .cold
        .owned = 1));
    assert!(!recovered(|status| status
        .snapshot
        .as_mut()
        .unwrap()
        .cold
        .reserved = 1));
    assert!(!recovered(|status| status
        .snapshot
        .as_mut()
        .unwrap()
        .applied
        .request = 1));
    assert!(!recovered(|status| status
        .snapshot
        .as_mut()
        .unwrap()
        .applied
        .desired = 3));
    assert!(!recovered(|status| status.generation += 1));
}

#[test]
fn a_saved_delay_receipt_needs_the_original_site_and_the_complete_send_row() {
    let mut graph = saved_delay_graph();
    let owners = [delay_owner(0, true)];
    let rows = Layout::Rack(2).materialize(&graph, &owners).unwrap();
    assert_eq!(rows[2], [0]);
    assert_ne!(rows, Layout::Rack(5).materialize(&graph, &owners).unwrap());
    assert_ne!(
        rows,
        Layout::Rack(2)
            .materialize(&graph, &[delay_owner(0, false)])
            .unwrap()
    );

    // An uncertain retarget cannot be acknowledged by a receipt
    // that moves the delay to Master or loses the saved Send.
    graph.sends[0].destination = 2;
    let recover = |desired: &LiveMixerRoutingGraph,
                   expected: &[Vec<u16>],
                   actual: &LiveMixerRoutingGraph,
                   chains,
                   cold| {
        recover_snapshot(
            desired,
            expected,
            actual,
            chains,
            ColdEvidence::MayDrain(cold),
            Some(cold),
            6400,
        )
    };
    let recovered = |chains| recover(&graph, &rows, &graph, chains, 0);
    assert!(recovered(rows.clone()).is_some());
    let mut wrong = rows.clone();
    wrong.swap(2, 5);
    assert!(recovered(wrong).is_none());
    let mut wrong = rows.clone();
    wrong[1].clear();
    assert!(recovered(wrong).is_none());
    let mut wrong = rows.clone();
    wrong[2][0] = wire::BYPASS;
    assert!(recovered(wrong).is_none());

    let mut reduced = graph.clone();
    reduced.strips.remove(1);
    let empty = Layout::dedicated(None)
        .unwrap()
        .materialize(&reduced, &[])
        .unwrap();
    assert!(recover(&reduced, &empty, &reduced, empty.clone(), 0).is_some());
    assert!(
        recover_snapshot(
            &reduced,
            &empty,
            &reduced,
            empty.clone(),
            ColdEvidence::MayDrain(0),
            None,
            6400
        )
        .is_some()
    );
    assert!(recover(&reduced, &empty, &graph, empty.clone(), 0).is_none());
    assert!(recover(&reduced, &empty, &reduced, rows.clone(), 0).is_none());
    let mut restored = saved_delay_graph();
    restored.strips[1].incarnation += 1;
    let fresh = Layout::dedicated(Some((2, 0)))
        .unwrap()
        .materialize(&restored, &[delay_owner(5, true)])
        .unwrap();
    assert!(recover(&restored, &fresh, &restored, fresh.clone(), 1).is_some());
    assert!(recover(&restored, &fresh, &saved_delay_graph(), fresh.clone(), 1).is_none());
    assert!(recover(&restored, &fresh, &restored, rows, 1).is_none());
}

#[test]
fn route_status_reads_the_exact_fixed_send_image() {
    let mut graph = LiveMixerRoutingGraph {
        ingress_epoch: 1,
        strips: vec![
            LiveMixerRouteStrip {
                slot: 0,
                role: 0,
                output: 1,
                incarnation: 1,
                level_db: 0.0,
                pan: 0.0,
                gate: 1.0,
            },
            LiveMixerRouteStrip {
                slot: 1,
                role: 2,
                output: u16::MAX,
                incarnation: 1,
                level_db: -6.0,
                pan: 0.0,
                gate: 1.0,
            },
        ],
        sends: vec![LiveMixerRouteSend {
            token: 1024,
            destination: 1,
            incarnation: 3,
            enabled: false,
            amount: 0.25,
            gate: 0.0,
        }],
        chains: vec![vec![]; 512],
    };
    graph.chains[1].push(1024);
    assert!(graph.valid_fixed_layout());
    let mut mixer = vec![1]; // Configured, before native Bind.
    mixer.extend_from_slice(&1_u64.to_le_bytes());
    mixer.extend_from_slice(&0_u64.to_le_bytes());
    for limit in [512_u16, 2048, 128] {
        mixer.extend_from_slice(&limit.to_le_bytes());
    }
    let mut reply = vec![VERSION];
    reply.extend_from_slice(&graph.ingress_epoch.to_le_bytes());
    reply.extend_from_slice(&256_u16.to_le_bytes());
    reply.extend_from_slice(&1024_u16.to_le_bytes());
    reply.extend_from_slice(&(mixer.len() as u32).to_le_bytes());
    reply.extend_from_slice(&mixer);
    encode_graph(&mut reply, &graph);
    let decoded = status(&reply).unwrap();
    assert_eq!(
        decoded.limits,
        Limits {
            entries: 2048,
            strips: 256,
            sends: 1024
        }
    );
    assert_eq!(decoded.strips, graph.strips);
    assert_eq!(decoded.sends, graph.sends);
    assert_eq!(
        &reply[reply.len() - 29..reply.len() - 16],
        &[0, 4, 3, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0],
    );
    assert!(status(&reply[..reply.len() - 1]).is_err());
    // A small valid graph cannot authorize an oversized session.
    for (offset, capacity) in [(9, 257_u16), (11, 1025_u16)] {
        let mut oversized = reply.clone();
        oversized[offset..offset + 2].copy_from_slice(&capacity.to_le_bytes());
        assert!(status(&oversized).is_err());
    }
    // A sparse graph can fit by count but address an unavailable
    // physical slot or token. Check both boundaries including offsets.
    let mut sparse = reply.clone();
    let body = 17 + mixer.len();
    let second = body + 2 + 37;
    let send = second + 37 + 2;
    sparse[9..11].copy_from_slice(&4_u16.to_le_bytes());
    sparse[11..13].copy_from_slice(&2_u16.to_le_bytes());
    sparse[second..second + 2].copy_from_slice(&3_u16.to_le_bytes());
    sparse[send..send + 2].copy_from_slice(&1025_u16.to_le_bytes());
    assert!(status(&sparse).is_ok());
    sparse[second..second + 2].copy_from_slice(&4_u16.to_le_bytes());
    assert!(status(&sparse).is_err());
    sparse[second..second + 2].copy_from_slice(&3_u16.to_le_bytes());
    sparse[send..send + 2].copy_from_slice(&1026_u16.to_le_bytes());
    assert!(status(&sparse).is_err());

    let enabled = reply.len() - 17;
    reply[enabled] = 2;
    assert!(status(&reply).is_err());
}
