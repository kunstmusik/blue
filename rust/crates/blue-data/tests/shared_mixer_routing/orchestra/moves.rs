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
