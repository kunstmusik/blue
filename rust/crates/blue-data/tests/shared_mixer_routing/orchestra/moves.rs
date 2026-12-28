use super::*;

fn edit(doc: &mut ProjectDocument, action: ArrangementEdit) -> ProjectChange {
    doc.submit(ProjectOperation::Arrangement(doc.arrangement_patch(action)))
        .unwrap()
        .unwrap()
}

#[test]
fn one_reserved_target_follows_the_original_owner_and_strip_through_history() {
    let mut doc = load(&super::super::multi::reversed());
    let (score, engine) = doc.prepare_clips(false, Default::default()).unwrap();
    let routing = doc
        .prepare_shared_cold_mixer_routing(&score, &engine)
        .unwrap();
    let ordinary = doc
        .prepare_shared_orchestra_bank(&score, &engine, &routing)
        .unwrap();
    assert!(
        !ordinary
            .startup_csd()
            .contains(";@blue-live-orchestra-cold")
    );
    let reserve =
        |from, to| doc.prepare_movable_shared_orchestra_bank(&score, &engine, &routing, from, to);
    for (from, to) in [(1, 7), (1, 1), (2, 8), (1, 64)] {
        assert!(reserve(from, to).is_err());
    }
    let bank = reserve(1, 8).unwrap();
    let other = reserve(1, 8).unwrap();
    let csd = bank.startup_csd();
    assert!(csd.contains(";@blue-clip-targets 1 7 8\n"));
    assert!(csd.contains(";@blue-live-orchestra-cold 8 96 97 111\n;@blue-live-orchestra-route 8 ga_bluemix_1_0 ga_bluemix_1_1\n;@blue-live-orchestra-mixer 112\n"));
    assert!(csd.contains("instr 112\t;Blue Mixer Instrument"));
    assert!(csd.contains("\ni112\t0.0\t-1\n"));
    assert!(bank.voice(8).is_none());
    let voice = bank.voice(1).unwrap();
    assert!(voice.prepare_move(&doc).is_err());
    let target = voice.owner().to_opaque_id();
    edit_builder_body(&mut doc, |body| body.text = "aTone poscil p5 *".into());
    let history = doc.history_state();
    let rename = |id: &str| ArrangementEdit::Renumber {
        target: target.clone(),
        id: id.into(),
    };
    let wrong = edit(&mut doc, rename("9"));
    assert!(voice.prepare_move(&doc).is_err());
    doc.replay(&wrong.inverse).unwrap();
    let action = edit(&mut doc, rename("8"));
    let xml = doc.project().unwrap().save_xml();
    let moved = voice.prepare_move(&doc).unwrap();
    assert_eq!((moved.target(), moved.from(), moved.to()), (1, 1, 8));
    assert_eq!(moved.history_state(), doc.history_state());
    assert_eq!(moved.revision(), doc.revision());
    assert_eq!(doc.project().unwrap().save_xml(), xml);
    assert!(moved.accepts_events(&score));
    voice.check_move(&moved).unwrap();
    assert!(bank.voice(7).unwrap().check_move(&moved).is_err());
    assert!(ordinary.voice(1).unwrap().prepare_move(&doc).is_err());
    assert!(other.voice(1).unwrap().check_move(&moved).is_err());
    let mut events = score.clone();
    events.clips[0].events[0].pfields[0] = 8.125;
    assert!(!bank.accepts_events(&events));
    assert!(moved.accepts_events(&events));
    let undo = doc.replay(&action.inverse).unwrap();
    let back = voice.prepare_move(&doc).unwrap();
    assert_eq!((back.from(), back.to()), (8, 1));
    assert_eq!(back.history_state(), history);
    assert!(!back.accepts_events(&events));
    events.clips[0].events[0].pfields.truncate(4);
    assert!(!moved.accepts_events(&events));
    doc.replay(&undo.inverse).unwrap();
    assert!(voice.prepare_move(&doc).unwrap().revision() > back.revision());
    let extra = mix(&mut doc, MixerEdit::AddSubchannel {});
    assert!(voice.prepare_move(&doc).is_err());
    doc.replay(&extra.inverse).unwrap();
    edit(&mut doc, ArrangementEdit::ReplaceWithGeneric { target });
    assert!(voice.prepare_move(&doc).is_err());
}

#[test]
fn moved_clip_refresh_is_bound_to_one_text_edit_and_the_original_assignment() {
    use blue_data::project::{ClipsEdit, ClipsSlot};
    let mut doc = load(&super::super::multi::reversed());
    let (score, engine) = doc.prepare_clips(false, Default::default()).unwrap();
    let graph = score.compiled_graph.as_ref().unwrap();
    let routing = doc.prepare_shared_mixer_routing(&score, &engine).unwrap();
    let reserve = || {
        doc.prepare_movable_shared_orchestra_bank(&score, &engine, &routing, 1, 8)
            .unwrap()
    };
    let bank = reserve();
    let foreign = reserve().voice(1).unwrap();
    let voice = bank.voice(1).unwrap();
    let target = voice.owner().to_opaque_id();
    let rename = edit(
        &mut doc,
        ArrangementEdit::Renumber {
            target: target.clone(),
            id: "8".into(),
        },
    );
    let moved = voice.prepare_move(&doc).unwrap();
    let revise = |doc: &mut ProjectDocument, text: &str| {
        let patch = doc.clips_patch(ClipsEdit::SetClipText {
            slot: ClipsSlot {
                scene_id: "loop".into(),
                group_id: "launcher".into(),
                track_id: "first".into(),
            },
            clip_id: "low".into(),
            text: text.into(),
        });
        doc.submit(ProjectOperation::Clips(patch)).unwrap().unwrap()
    };
    for bad in [
        "i1 0 3.9 330 0.12",
        "i8 0 3.9 330",
        "i8.1 0 3.9 330 0.12",
        "i7 0 3.9 330 0.12",
    ] {
        let change = revise(&mut doc, bad);
        assert!(
            voice
                .prepare_moved_clip(&moved, &doc, &change.inverse)
                .is_err()
        );
        doc.replay(&change.inverse).unwrap();
    }
    let mut fork = doc.clone();
    let sibling = revise(&mut fork, "i8 0 3.9 550 0.12");
    let changed = revise(&mut doc, "i8 0 3.9 330 0.12");
    assert_eq!(fork.revision(), doc.revision());
    assert!(
        voice
            .prepare_moved_clip(&moved, &doc, &sibling.inverse)
            .is_err()
    );
    assert!(
        foreign
            .prepare_moved_clip(&moved, &doc, &changed.inverse)
            .is_err()
    );
    let update = voice
        .prepare_moved_clip(&moved, &doc, &changed.inverse)
        .unwrap();
    assert_eq!(update.clip_id, "low");
    assert_eq!(update.events[0].pfields[0], 8.);
    assert_eq!(update.events[0].pfields[3], 330.);
    assert!(graph.instruments.contains_key(&1) && !graph.instruments.contains_key(&8));
    assert_eq!(score.clips[0].events[0].pfields[0], 1.);
    let original = doc
        .prepare_clip_updates(graph, Some(&["low".into()].into()))
        .unwrap();
    assert_eq!(original.refusals.len(), 1);
    assert!(original.updates.is_empty());

    edit(&mut fork, ArrangementEdit::ReplaceWithGeneric { target });
    assert!(
        voice
            .prepare_moved_clip(&moved, &fork, &sibling.inverse)
            .is_err()
    );
    doc.replay(&changed.inverse).unwrap();
    doc.replay(&rename.inverse).unwrap();
    let restored = voice.prepare_move(&doc).unwrap();
    let next = revise(&mut doc, "i1 0 3.9 330 0.12");
    assert!(
        voice
            .prepare_moved_clip(&moved, &doc, &next.inverse)
            .is_err()
    );
    let update = voice
        .prepare_moved_clip(&restored, &doc, &next.inverse)
        .unwrap();
    assert_eq!(update.events[0].pfields[0], 1.);
}
