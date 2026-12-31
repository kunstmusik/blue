use blue_data::project::{
    BsbEdit, EditError, EffectEdit, MixerEdit, ProjectChange, ProjectDocument, ProjectOperation,
};

const STUDY: &str = include_str!("../../../fixtures/mixer-insert-study.blue");

fn submit(doc: &mut ProjectDocument, edit: MixerEdit) -> Result<Option<ProjectChange>, EditError> {
    doc.submit(ProjectOperation::Mixer(doc.mixer_patch(edit)))
}

fn edit(target: &str, values: &[f64]) -> MixerEdit {
    MixerEdit::EditEffect {
        target: target.to_owned(),
        edits: values
            .iter()
            .map(|&value| EffectEdit::Widget {
                edit: BsbEdit::SetValue {
                    widget: "pre-knob".into(),
                    value,
                },
            })
            .collect(),
    }
}

fn load(xml: &str, prefix: &str) -> ProjectDocument {
    let mut doc = ProjectDocument::default();
    assert!(doc.load_xml(xml, prefix, prefix).ok);
    doc
}

fn master_pre(doc: &ProjectDocument) -> Vec<String> {
    doc.mixer_snapshot()
        .channels
        .last()
        .unwrap()
        .pre
        .iter()
        .map(|entry| entry.id.clone())
        .collect()
}

fn xml(doc: &ProjectDocument) -> String {
    doc.project().unwrap().checked_save_xml().unwrap()
}

#[test]
fn retained_document_and_discarded_draft_survive_edits_bypass_and_replay() {
    let mut doc = load(STUDY, "source");
    let retained = doc.clone();
    let savepoint = doc.history_state();
    let before = xml(&doc);
    let csd = doc.to_csd().unwrap();
    let target = master_pre(&doc).pop().unwrap();
    let sibling = doc.mixer_snapshot().channels.last().unwrap().post[0]
        .id
        .clone();
    let sibling_effect = doc.effect_snapshot(&sibling).unwrap();

    let mut draft = doc.clone();
    submit(&mut draft, edit(&target, &[0.75])).unwrap().unwrap();
    assert_ne!(xml(&draft), before);
    drop(draft);
    assert_eq!(xml(&doc), before);
    assert_eq!(doc.history_state(), savepoint);

    let edited = submit(&mut doc, edit(&target, &[0.6, 0.8]))
        .unwrap()
        .unwrap();
    let reader = doc.clone();
    let enabled_xml = xml(&reader);
    assert!(reader.mixer_snapshot().channels.last().unwrap().pre[0].enabled);
    let bypass = |enabled| MixerEdit::SetEntryEnabled {
        target: target.clone(),
        enabled,
    };
    let bypassed = submit(&mut doc, bypass(false)).unwrap().unwrap();
    let changed = xml(&doc);
    assert_ne!(changed, before);
    assert_ne!(changed, enabled_xml);
    assert_eq!(xml(&reader), enabled_xml);
    assert_eq!(doc.effect_snapshot(&sibling).unwrap(), sibling_effect);
    assert_eq!(doc.revision(), 2);
    assert_eq!(xml(&retained), before);
    assert_eq!(retained.to_csd().unwrap(), csd);
    assert_eq!(retained.history_state(), savepoint);
    assert_eq!(retained.revision(), 0);

    let enable_redo = doc.replay(&bypassed.inverse).unwrap();
    let edit_redo = doc.replay(&edited.inverse).unwrap();
    assert_eq!(doc.history_state(), savepoint);
    assert_eq!(doc.revision(), 4);
    assert_eq!(doc.to_csd().unwrap(), csd);
    assert_eq!(xml(&doc), before);

    assert!(submit(&mut doc, bypass(true)).unwrap().is_none());
    assert_eq!(
        submit(&mut doc, edit(&target, &[0.6, 2.0])).unwrap_err(),
        EditError::InvalidBsbValue,
    );
    assert_eq!(doc.revision(), 4);
    assert_eq!(doc.history_state(), savepoint);
    doc.replay(&edit_redo.inverse).unwrap();
    doc.replay(&enable_redo.inverse).unwrap();
    assert_eq!(doc.revision(), 6);
    assert_eq!(xml(&doc), changed);
    assert!(reader.mixer_snapshot().channels.last().unwrap().pre[0].enabled);
    assert_eq!(xml(&reader), enabled_xml);
    assert_eq!(master_pre(&doc), [target]);
    let reopened = load(&changed, "reopened");
    assert_eq!(xml(&reopened), changed);
    assert_eq!(reopened.to_csd().unwrap(), doc.to_csd().unwrap());
    assert_eq!(reopened.to_disk_csd().unwrap(), doc.to_disk_csd().unwrap());
}

#[test]
fn effect_ids_do_not_recycle_after_an_abandoned_redo() {
    let mut doc = load(STUDY, "allocation");
    let initial = master_pre(&doc);
    let target = initial[0].clone();
    let duplicate = MixerEdit::DuplicateEffect { target };
    let original = doc.history_state();
    let first = submit(&mut doc, duplicate.clone()).unwrap().unwrap();
    let first_keys = master_pre(&doc);
    let redo = doc.replay(&first.inverse).unwrap();
    assert_eq!(doc.history_state(), original);
    assert_eq!(master_pre(&doc), initial);
    let second = submit(&mut doc, duplicate).unwrap().unwrap();
    let second_keys = master_pre(&doc);
    assert_eq!(first_keys[0], second_keys[0]);
    assert_ne!(first_keys[1], second_keys[1]);
    let second_redo = doc.replay(&second.inverse).unwrap();
    assert_eq!(doc.history_state(), original);
    assert_eq!(
        doc.replay(&redo.inverse).unwrap_err(),
        EditError::RedoUnavailable
    );
    assert_eq!(doc.revision(), 4);
    doc.replay(&second_redo.inverse).unwrap();
    assert_eq!(doc.revision(), 5);
    assert_eq!(master_pre(&doc), second_keys);
}
