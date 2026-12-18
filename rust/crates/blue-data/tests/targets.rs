use blue_data::project::{ProjectDocument, ProjectEdit};

const XML: &str = include_str!("targets.blue");
fn loaded() -> ProjectDocument {
    let mut doc = ProjectDocument::default();
    let report = doc.load_xml(XML, "targets.blue", "shared");
    assert!(report.ok, "{report:?}");
    doc
}
fn edit() -> ProjectEdit {
    ProjectEdit {
        instrument: None,
        title: Some("Changed".into()),
        score_text: Some("i1 0 2 777 0.2".into()),
    }
}
fn save(doc: &ProjectDocument) -> String {
    doc.project().unwrap().save_xml()
}

#[test]
fn nested_phrases_keep_identity_across_copy_undo_and_redo() {
    let original = loaded();
    let mut doc = original.clone();
    let before = original.score_targets();
    assert_eq!(before.len(), 2);
    assert_eq!(before[0].name, before[1].name);
    assert_ne!(before[0].id, before[1].id);
    let initial = doc.to_csd().unwrap();
    assert!(initial.contains("550"));
    let patch = doc.patch(Some(before[1].id.clone()), edit());
    let undo = doc.apply_patch(patch.clone()).unwrap();
    let after = doc.score_targets();
    assert_eq!(before[0], after[0]);
    assert_eq!(before[1].id, after[1].id);
    assert_eq!(after[1].text, "i1 0 2 777 0.2");
    assert_eq!(original.score_targets(), before);
    let xml = save(&doc);
    let csd = doc.to_csd().unwrap();
    assert!(csd.contains("777") && !csd.contains("550"));
    let redo = doc.apply_patch(undo).unwrap();
    assert!(doc.apply_patch(patch).is_err());
    assert_eq!(doc.score_targets(), before);
    assert_eq!(save(&doc), save(&original));
    assert_eq!(doc.to_csd().unwrap(), initial);
    doc.apply_patch(redo).unwrap();
    assert_eq!(doc.score_targets(), after);
    assert_eq!(save(&doc), xml);
    assert_eq!(doc.to_csd().unwrap(), csd);
    assert!(doc.load_xml(&xml, "saved.blue", "shared").ok);
    assert_eq!(save(&doc), xml);
    assert_ne!(doc.score_targets()[1].id, after[1].id);
    assert_eq!(doc.score_targets()[1].text, after[1].text);
}

#[test]
fn rejected_patches_leave_title_score_and_revision_untouched() {
    let mut doc = loaded();
    let before = save(&doc);
    let id = doc.score_targets()[1].id.clone();
    let other = loaded();
    let foreign = other.score_targets()[1].id.clone();
    let old = doc.patch(Some(id.clone()), edit());
    assert!(doc.load_xml(XML, "targets.blue", "shared").ok);
    let current = doc.score_targets()[1].id.clone();
    let mut invalid = doc.patch(Some(current.clone()), edit());
    invalid.edit.score_text = Some("\0".into());
    for patch in [
        old,
        invalid,
        other.patch(Some(foreign.clone()), edit()),
        doc.patch(Some(foreign), edit()),
        doc.patch(Some(id), edit()),
        doc.patch(None, edit()),
        doc.patch(Some(format!("{current}0")), edit()),
    ] {
        assert!(doc.apply_patch(patch).is_err());
        assert_eq!(save(&doc), before);
        assert_eq!(doc.revision(), 0);
    }
    let stale = doc.patch(Some(current), edit());
    doc.edit(edit()).unwrap();
    assert!(doc.apply_patch(stale).is_err());
    assert_eq!(doc.score_targets()[1].text, "i1 0 2 550 0.2");
}

#[test]
fn only_history_inverses_are_refreshed_for_chained_replay() {
    let mut doc = loaded();
    let original = save(&doc);
    let targets = doc.score_targets();
    let first = doc.patch(Some(targets[0].id.clone()), edit());
    let stale = first.clone();
    let mut undo_first = doc.apply_patch(first).unwrap();
    let second = doc.patch(Some(targets[1].id.clone()), edit());
    let undo_second = doc.apply_patch(second).unwrap();
    let final_xml = save(&doc);
    let mut redo_second = doc.apply_patch(undo_second).unwrap();
    assert!(doc.apply_patch(undo_first.clone()).is_err());
    undo_first.revision = doc.revision();
    let redo_first = doc.apply_patch(undo_first).unwrap();
    assert_eq!(save(&doc), original);
    assert!(doc.apply_patch(stale).is_err());
    doc.apply_patch(redo_first).unwrap();
    redo_second.revision = doc.revision();
    doc.apply_patch(redo_second).unwrap();
    assert_eq!(save(&doc), final_xml);
    assert_eq!(doc.revision(), 6);
}
