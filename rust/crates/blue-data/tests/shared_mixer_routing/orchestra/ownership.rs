use super::*;
use blue_data::project::SharedOrchestraBank;

fn bank(doc: &ProjectDocument) -> SharedOrchestraBank {
    let (score, engine) = doc.prepare_clips(true, Default::default()).unwrap();
    let routing = doc
        .prepare_shared_cold_mixer_routing(&score, &engine)
        .unwrap();
    doc.prepare_shared_orchestra_bank(&score, &engine, &routing)
        .unwrap()
}

fn arrange(doc: &mut ProjectDocument, edit: ArrangementEdit) -> ProjectChange {
    let patch = doc.arrangement_patch(edit);
    doc.submit(ProjectOperation::Arrangement(patch))
        .unwrap()
        .unwrap()
}

#[test]
fn withdrawal_uses_the_original_strip_and_no_unpublished_source_even_after_replay() {
    for (number, peer) in [(1, 7), (7, 1)] {
        for remove in [false, true] {
            let mut doc = load(&super::super::multi::reversed());
            let startup = bank(&doc);
            let voice = startup.voice(number).unwrap();
            let independent = bank(&doc).voice(number).unwrap();
            let other = startup.voice(peer).unwrap();
            assert_eq!(voice.owner_enabled(&doc), Some(true));
            assert!(voice.prepare_owner_change(&doc).is_err());
            edit_builder_body(&mut doc, |edit| edit.text = "aTone poscil".into());
            edit_high(&mut doc, "aHigh poscil");
            assert!(voice.prepare_replacement(&doc).is_err());
            let history = doc.history_state();
            let target = voice.owner().to_opaque_id();
            let edit = if remove {
                ArrangementEdit::Remove { target }
            } else {
                ArrangementEdit::SetEnabled {
                    target,
                    enabled: false,
                }
            };
            let action = arrange(&mut doc, edit);
            let xml = doc.project().unwrap().save_xml();
            assert_eq!(voice.owner_enabled(&doc), Some(false));
            let off = voice.prepare_owner_change(&doc).unwrap();
            assert_eq!(off.target(), number);
            assert!(!off.active());
            assert_eq!(off.history_state(), doc.history_state());
            assert_eq!(off.revision(), doc.revision());
            assert_eq!(doc.project().unwrap().save_xml(), xml);
            voice.check_owner_change(&off).unwrap();
            assert!(other.check_owner_change(&off).is_err());
            assert!(independent.check_owner_change(&off).is_err());
            assert!(other.prepare_owner_change(&doc).is_err());

            let undo = doc.replay(&action.inverse).unwrap();
            let on = voice.prepare_owner_change(&doc).unwrap();
            assert!(on.active());
            assert_eq!(on.history_state(), history);
            assert!(on.revision() > off.revision());
            assert!(voice.prepare_replacement(&doc).is_err());
            doc.replay(&undo.inverse).unwrap();
            let again = voice.prepare_owner_change(&doc).unwrap();
            assert!(!again.active());
            assert_eq!(again.history_state(), off.history_state());
            assert!(again.revision() > on.revision());
        }
    }
}

#[test]
fn rebuilding_a_deleted_branch_cannot_hide_a_changed_peer_or_acquire_a_new_owner() {
    let mut doc = load(&super::super::multi::reversed());
    let startup = bank(&doc);
    let voice = startup.voice(7).unwrap();
    let target = voice.owner().to_opaque_id();
    let remove = arrange(
        &mut doc,
        ArrangementEdit::Remove {
            target: target.clone(),
        },
    );
    let changed = edit_builder_body(&mut doc, |edit| {
        edit.global_orc = Some("giOther init 2".into())
    });
    assert!(voice.prepare_owner_change(&doc).is_err());
    doc.replay(&changed.inverse).unwrap();
    let added = mix(&mut doc, MixerEdit::AddSubchannel {});
    assert!(voice.prepare_owner_change(&doc).is_err());
    doc.replay(&added.inverse).unwrap();
    let duplicate = arrange(&mut doc, ArrangementEdit::AddAt { id: "7".into() });
    assert_eq!(voice.owner_enabled(&doc), None);
    assert!(voice.prepare_owner_change(&doc).is_err());
    doc.replay(&duplicate.inverse).unwrap();
    assert!(!voice.prepare_owner_change(&doc).unwrap().active());
    doc.replay(&remove.inverse).unwrap();
    assert!(voice.prepare_owner_change(&doc).unwrap().active());
    let replace = arrange(&mut doc, ArrangementEdit::ReplaceWithGeneric { target });
    assert_eq!(voice.owner_enabled(&doc), None);
    assert!(voice.prepare_owner_change(&doc).is_err());
    doc.replay(&replace.inverse).unwrap();
    assert!(voice.prepare_owner_change(&doc).unwrap().active());
}
