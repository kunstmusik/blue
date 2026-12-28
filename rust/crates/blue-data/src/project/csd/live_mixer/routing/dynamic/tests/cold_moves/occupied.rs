use super::*;

fn rows(pass: &LiveMixerRoutingStartup) -> Vec<&str> {
    pass.csd_text
        .lines()
        .filter_map(|s| s.strip_prefix(";@blue-live-mixer-site"))
        .collect()
}

#[test]
fn startup_rows_and_receipts_agree_across_sends_bypass_and_history() {
    let mut doc = load(STUDY);
    let source = doc.mixer_snapshot().channels[0].id.clone();
    insert(&mut doc, &source, MixerTap::Post, GAIN);
    let saved = doc.mixer_snapshot().channels[0].post[1].id.clone();
    edit(
        &mut doc,
        MixerEdit::MoveEntry {
            target: saved.clone(),
            tap: MixerTap::Post,
            index: 0,
        },
    );
    insert(&mut doc, &source, MixerTap::Post, GAIN);
    let other = doc.mixer_snapshot().channels[0].post[2].id.clone();
    let plan = doc.to_realtime_engine_plan().unwrap();
    assert!(doc.prepare_live_mixer_startup(&plan).is_err());
    assert!(doc.prepare_dynamic_mixer_routing(&plan).is_err());
    let pass = doc.prepare_cold_mixer_routing(&plan).unwrap();
    let initial = pass.dynamic_owners().unwrap();
    assert_eq!(rows(&pass), ["", " 0 1024 1", "", " 1025", "", "", "", ""]);
    assert_eq!(pass.graph.chains[1], [1024]);
    assert_eq!(
        initial.cold_placements(),
        [(saved.clone(), 1, 0), (other.clone(), 1, 1)]
    );
    assert!(initial.matches_cold_inserts(&doc.live_mixer_routing_update(&pass).unwrap()));
    pass.live_state(&plan, &doc).unwrap();
    edit(
        &mut doc,
        MixerEdit::DuplicateEffect {
            target: saved.clone(),
        },
    );
    let copy = doc.mixer_snapshot().channels[0].post[1].id.clone();
    assert_ne!(copy, saved);
    assert_ne!(copy, other);
    let (_, copied) = resolve(&doc, &pass, &initial);
    assert_eq!(copied.cold_placements()[1], (copy.clone(), 1, 0));
    edit(
        &mut doc,
        MixerEdit::MoveEntry {
            target: saved.clone(),
            tap: MixerTap::Post,
            index: 4,
        },
    );
    let (_, moved) = resolve(&doc, &pass, &copied);
    assert_eq!(
        moved.cold_placements(),
        [(copy.clone(), 1, 0), (other, 1, 1), (saved.clone(), 1, 1)]
    );
    edit(
        &mut doc,
        MixerEdit::SetEntryEnabled {
            target: saved.clone(),
            enabled: false,
        },
    );
    let mut bypass = doc.live_mixer_routing_update(&pass).unwrap();
    assert!(bypass.effect().processors[2].matches_owner(&pass.initial().processors[0]));
    assert!(!bypass.effect().processors[2].enabled);
    let mut stale = bypass.clone();
    let bypassed = bypass.resolve_dynamic(&moved, 256, 1024).unwrap();
    assert_eq!(bypassed.cold_placements(), moved.cold_placements());
    let removal = edit(&mut doc, MixerEdit::RemoveEntry { target: copy });
    let (_, removed) = resolve(&doc, &pass, &bypassed);
    let undo = doc.replay(&removal.inverse).unwrap();
    let (_, restored) = resolve(&doc, &pass, &removed);
    assert_eq!(restored.cold_placements(), bypassed.cold_placements());
    doc.replay(&undo.inverse).unwrap();
    let (_, redone) = resolve(&doc, &pass, &restored);
    assert_eq!(redone.cold_placements(), removed.cold_placements());
    assert!(stale.resolve_dynamic(&redone, 256, 1024).is_err());
    let foreign = prepare(&doc);
    assert!(
        doc.live_mixer_routing_update(&foreign)
            .unwrap()
            .resolve_dynamic(&redone, 256, 1024)
            .is_err()
    );
}

#[test]
fn delays_bind_in_render_order_and_move_by_stored_ordinal() {
    let delay = include_str!("../../../../../../../../../../fixtures/live-delay.blue")
        .split_once("<code>")
        .unwrap()
        .1
        .split_once("</code>")
        .unwrap()
        .0;
    let mut doc = load(STUDY);
    let room = bus(&doc, 0);
    let upstream = bus(&doc, 1);
    let master = doc.mixer_snapshot().channels.last().unwrap().id.clone();
    insert(&mut doc, &room, MixerTap::Post, delay);
    insert(&mut doc, &upstream, MixerTap::Pre, GAIN);
    insert(&mut doc, &master, MixerTap::Pre, GAIN);
    insert(&mut doc, &master, MixerTap::Post, delay);
    let mut plan = doc.to_realtime_engine_plan().unwrap();
    let pass = doc.prepare_cold_mixer_routing(&plan).unwrap();
    let owners = pass.dynamic_owners().unwrap();
    // Upstream is stored second, but its output feeds Room.
    assert_eq!(
        rows(&pass),
        ["", " 1024", "", " 1025 0", " 1", "", " 2", " 3"]
    );
    assert!(
        pass.csd_text
            .contains("blueWarm[0] create opcoderef(\"blueEffect1\")")
    );
    assert!(
        pass.csd_text
            .contains("blueWarm[3] create opcoderef(\"blueEffect3\")")
    );
    assert!(
        !pass
            .csd_text
            .contains("aBlueWet2_0, aBlueWet2_1 = blueEffect2(")
    );
    let id = owners.cold_placements()[0].0.clone();
    edit(
        &mut doc,
        MixerEdit::MoveEntryTo {
            target: id.clone(),
            channel: upstream,
            tap: MixerTap::Pre,
            index: 1,
        },
    );
    let mut proposal = doc.live_mixer_routing_update(&pass).unwrap();
    assert!(proposal.effect().processors[1].matches_owner(&pass.initial().processors[0]));
    let next = proposal.resolve_dynamic(&owners, 256, 1024).unwrap();
    assert_eq!(next.cold_placements()[1], (id, 4, 0));
    plan.playback.csd_text.push_str("\n; changed");
    assert!(!pass.matches_plan(&plan));
}

#[test]
fn disabled_gaps_and_master_pre_do_not_duplicate_the_stock_processor() {
    let mut doc = load(STUDY);
    let source = doc.mixer_snapshot().channels[0].id.clone();
    let master = doc.mixer_snapshot().channels.last().unwrap().id.clone();
    insert(&mut doc, &source, MixerTap::Pre, GAIN);
    let off = doc.mixer_snapshot().channels[0].pre[0].id.clone();
    edit(
        &mut doc,
        MixerEdit::SetEntryEnabled {
            target: off.clone(),
            enabled: false,
        },
    );
    insert(&mut doc, &master, MixerTap::Pre, GAIN);
    let pass = prepare(&doc);
    let owners = pass.dynamic_owners().unwrap();
    assert_eq!(rows(&pass), ["", " 1024", "", " 1025", "", "", " 1", ""]);
    assert_eq!(owners.cold_placements()[0], (off.clone(), 0, 0));
    assert!(!pass.csd_text.contains("blueWarm[0] create"));
    assert!(
        !pass
            .csd_text
            .contains("aBlueWet1_0, aBlueWet1_1 = blueEffect1(")
    );
    let invalid = edit(
        &mut doc,
        MixerEdit::EditEffect {
            target: off,
            edits: vec![definition("aout1 = tanh(ain1)\naout2 = ain2")],
        },
    );
    assert!(doc.live_mixer_routing_update(&pass).is_err());
    assert!(
        doc.prepare_cold_mixer_routing(&doc.to_realtime_engine_plan().unwrap())
            .is_err()
    );
    doc.replay(&invalid.inverse).unwrap();
    assert!(owners.matches_cold_inserts(&doc.live_mixer_routing_update(&pass).unwrap()));
}
