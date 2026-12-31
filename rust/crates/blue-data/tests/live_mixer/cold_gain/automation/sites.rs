//! An empty pass can adopt a new writer at any qualified chain position.
//! Once installed, its placement is part of the receipt.
use super::*;

#[test]
fn either_tap_on_each_startup_strip_keeps_its_writer_through_removal_and_replay() {
    for (strip, tap, site) in [
        (0, MixerTap::Pre, 0),
        (0, MixerTap::Post, 1),
        (1, MixerTap::Pre, 2),
        (1, MixerTap::Post, 3),
        (2, MixerTap::Pre, 4),
        (2, MixerTap::Post, 5),
    ] {
        let (mut doc, _) = empty(&study());
        let channel = doc.mixer_snapshot().channels[strip].id.clone();
        let plan = doc.to_realtime_engine_plan().unwrap();
        let cold = doc.prepare_cold_mixer_routing(&plan).unwrap();
        let effect = automated(&doc, &manual_gain_study());
        let paste = edit(
            &mut doc,
            MixerEdit::PasteEffect {
                channel,
                tap,
                after: None,
                effect,
            },
        );
        let mut install = doc
            .live_mixer_routing_with_inserted_gain(&cold, &plan)
            .unwrap();
        let mut stale = install.clone();
        let active = install
            .resolve_dynamic(&cold.dynamic_owners().unwrap(), 16, 16)
            .unwrap();
        let lane = active.inserted_gain_automation().unwrap();
        assert_eq!((lane.site, lane.before), (site, 0));
        assert_eq!(active.cold_placements(), [(lane.owner.clone(), site, 0)]);
        assert!(active.cold_manual_gains().is_empty());
        assert!(doc.live_mixer_routing_update(&cold).is_err());
        let fresh = doc.to_realtime_engine_plan().unwrap();
        let writer = fresh
            .controls
            .iter()
            .find(|control| {
                control.owner == lane.owner && control.parameter_id == lane.binding.parameter_id()
            })
            .unwrap();
        assert!(writer.manual_locked);
        assert_eq!(writer.automation.as_ref(), Some(&lane.automation));

        let redo = doc.replay(&paste.inverse).unwrap();
        let vacant = doc
            .live_mixer_routing_update(&cold)
            .unwrap()
            .resolve_dynamic(&active, 16, 16)
            .unwrap();
        assert!(vacant.inserted_gain_automation().is_none());
        assert!(stale.resolve_dynamic(&vacant, 16, 16).is_err());
        doc.replay(&redo.inverse).unwrap();
        let restored = doc
            .live_mixer_routing_with_inserted_gain(&cold, &plan)
            .unwrap()
            .resolve_dynamic(&vacant, 16, 16)
            .unwrap();
        assert_eq!(restored.inserted_gain_automation(), Some(lane));
    }
}

#[test]
fn a_gain_can_start_on_either_side_of_a_fixed_post_send_but_cannot_cross_it() {
    let (mut doc, _) = empty(&study());
    let source = doc.mixer_snapshot().channels[0].id.clone();
    let bus = doc.mixer_snapshot().channels[1].id.clone();
    edit(
        &mut doc,
        MixerEdit::AddSend {
            channel: source.clone(),
            tap: MixerTap::Post,
            destination: bus,
        },
    );
    let plan = doc.to_realtime_engine_plan().unwrap();
    let cold = doc.prepare_cold_mixer_routing(&plan).unwrap();
    let effect = automated(&doc, &manual_gain_study());
    edit(
        &mut doc,
        MixerEdit::PasteEffect {
            channel: source,
            tap: MixerTap::Post,
            after: None,
            effect,
        },
    );
    let install = |doc: &ProjectDocument| {
        doc.live_mixer_routing_with_inserted_gain(&cold, &plan)
            .unwrap()
    };
    let after = install(&doc)
        .resolve_dynamic(&cold.dynamic_owners().unwrap(), 16, 16)
        .unwrap();
    let owner = after.inserted_gain_automation().unwrap().owner.clone();
    assert_eq!(after.cold_placements(), [(owner.clone(), 1, 1)]);
    edit(
        &mut doc,
        MixerEdit::MoveEntry {
            target: owner.clone(),
            tap: MixerTap::Post,
            index: 0,
        },
    );
    let mut before = install(&doc);
    assert_eq!(before.cold_placements(), [(owner.clone(), 1, 0)]);
    assert!(before.resolve_dynamic(&after, 16, 16).is_err());
    assert!(
        after
            .with_inserted_gain_curve(
                doc.live_mixer_inserted_gain_curve(&cold, &plan).unwrap(),
                16,
                16
            )
            .is_err()
    );
    let fresh = install(&doc)
        .resolve_dynamic(&cold.dynamic_owners().unwrap(), 16, 16)
        .unwrap();
    assert_eq!(fresh.cold_placements(), [(owner, 1, 0)]);
    let send = doc.mixer_snapshot().channels[0].post[1].id.clone();
    edit(&mut doc, MixerEdit::RemoveEntry { target: send });
    assert!(
        doc.live_mixer_routing_with_inserted_gain(&cold, &plan)
            .is_err()
    );
    assert!(doc.live_mixer_inserted_gain_curve(&cold, &plan).is_err());
}
