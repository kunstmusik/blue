use blue_data::project::{InstrumentEdit, ProjectDocument, ProjectEdit};

const SINE: &str = include_str!("../../../../skills/blue-projects/assets/example.blue");
const BODY: &str = "outs 0, 0\n\t; <&>\r\n  ";

fn load(xml: &str) -> ProjectDocument {
    let mut doc = ProjectDocument::default();
    let report = doc.load_xml(xml, "sine.blue", "same:seed");
    assert!(report.ok, "{report:?}");
    doc
}

fn change(target: &str) -> ProjectEdit {
    ProjectEdit {
        instrument: Some(InstrumentEdit {
            target: target.into(),
            text: BODY.into(),
            ..Default::default()
        }),
        title: Some("Edited".into()),
        score_text: Some("i1 0 1".into()),
    }
}

#[test]
fn combined_edit_round_trips_and_regenerates() {
    let mut doc = load(SINE);
    let original = doc.project().unwrap().save_xml();
    let voice = doc.instrument_targets().remove(0);
    let undo = doc.edit(change(&voice.id)).unwrap();
    assert_eq!(undo.instrument.as_ref().unwrap().text, voice.text.unwrap());
    let edited = doc.project().unwrap().save_xml();
    assert!(doc.to_csd().unwrap().contains("instr 1\t;Sine\nouts 0, 0"));
    let mut copy = load(&edited);
    assert_eq!(copy.instrument_targets()[0].text.as_deref(), Some(BODY));
    assert!(copy.edit(change(&voice.id)).is_err());
    let redo = doc.edit(undo).unwrap();
    assert_eq!(doc.project().unwrap().save_xml(), original);
    doc.edit(redo).unwrap();
    assert_eq!(doc.project().unwrap().save_xml(), edited);
}

#[test]
fn duplicate_labels_and_disabled_assignments_are_independent() {
    let extra = r#"<instrumentAssignment arrangementId="1" isEnabled="false">
    <instrument type="blue.orchestra.GenericInstrument"><name>Sine</name></instrument>
    </instrumentAssignment></arrangement>"#;
    let mut doc = load(&SINE.replace("</arrangement>", extra));
    let voices = doc.instrument_targets();
    assert_eq!(voices[0].name, voices[1].name);
    assert_eq!(voices[0].arrangement_id, voices[1].arrangement_id);
    assert!(voices[0].enabled && !voices[1].enabled);
    assert_ne!(voices[0].id, voices[1].id);
    let key = doc.assignment_key(&voices[1].id).unwrap();
    assert_eq!(key.to_opaque_id(), voices[1].id);
    assert_ne!(doc.assignment_key(&voices[0].id).unwrap(), key);
    assert!(doc.assignment_key(&doc.score_targets()[0].id).is_none());
    doc.edit(change(&voices[1].id)).unwrap();
    let after = doc.instrument_targets();
    assert_eq!(after[0], voices[0]);
    assert_eq!(after[1].text.as_deref(), Some(BODY));
    assert!(!after[1].enabled);
    assert_eq!(doc.assignment_key(&after[1].id), Some(key));
    let canonical = doc.project().unwrap().save_xml();
    let reopened = load(&canonical);
    assert!(reopened.assignment_key(&after[1].id).is_none());
}

#[test]
fn invalid_combined_edits_leave_all_fields_untouched() {
    let mut doc = load(SINE);
    let original = doc.project().unwrap().save_xml();
    let id = &doc.instrument_targets()[0].id;
    let score = &doc.score_targets()[0].id;
    for bad in [score.clone(), format!("{id}0"), format!("{id}9")] {
        assert!(doc.edit(change(&bad)).is_err());
    }
    let mut invalid = change(id);
    invalid.instrument.as_mut().unwrap().text.push('\0');
    assert!(doc.edit(invalid).is_err());
    let wrong_score = doc.patch(Some(id.clone()), change(id));
    assert!(doc.apply_patch(wrong_score).is_err());
    assert_eq!(doc.revision(), 0);
    assert_eq!(doc.project().unwrap().save_xml(), original);
    let stale = doc.patch(Some(score.clone()), change(id));
    doc.edit(change(id)).unwrap();
    assert!(doc.apply_patch(stale).is_err());
}

#[test]
fn script_bodies_are_read_only() {
    let mut doc = load(&SINE.replace("GenericInstrument", "PythonInstrument"));
    let original = doc.project().unwrap().save_xml();
    let voice = &doc.instrument_targets()[0];
    assert_eq!(voice.kind, "blue.orchestra.PythonInstrument");
    assert_eq!(voice.text, None);
    assert!(doc.edit(change(&voice.id)).is_err());
    assert_eq!(doc.project().unwrap().save_xml(), original);
}

#[test]
fn expanded_editor_fields_commit_atomically_and_replay_without_retargeting() {
    use blue_data::project::{ChangeKind, EditError, ProjectOperation};
    let mut doc = load(SINE);
    let original = doc.project().unwrap().save_xml();
    let id = doc.instrument_targets()[0].id.clone();
    let score = doc.score_targets()[0].id.clone();
    let mut combined = change(&id);
    let instrument = combined.instrument.as_mut().unwrap();
    instrument.comment = Some("two\tlines <&>\r\n ".into());
    instrument.global_orc = Some("giTest init 0.5".into());
    instrument.global_sco = Some("; global score\n".into());
    let operation =
        |doc: &ProjectDocument, edit| ProjectOperation::Text(doc.patch(Some(score.clone()), edit));
    for field in 0..3 {
        let mut bad = combined.clone();
        let i = bad.instrument.as_mut().unwrap();
        let invalid = [&mut i.comment, &mut i.global_orc, &mut i.global_sco][field]
            .as_mut()
            .unwrap();
        invalid.push('\0');
        assert_eq!(
            doc.submit(operation(&doc, bad)).unwrap_err(),
            EditError::InvalidProjectText
        );
        assert_eq!(doc.revision(), 0);
        assert_eq!(doc.project().unwrap().save_xml(), original);
    }
    let committed = doc
        .submit(operation(&doc, combined.clone()))
        .unwrap()
        .unwrap();
    assert_eq!(
        committed.kind,
        ChangeKind::Text {
            title: true,
            score: true,
            instrument: true
        }
    );
    let edited = doc.project().unwrap().save_xml();
    let voice = doc.instrument_targets().remove(0);
    assert_eq!(voice.comment.as_deref(), Some("two\tlines <&>\r\n "));
    assert_eq!(voice.global_orc.as_deref(), Some("giTest init 0.5"));
    assert_eq!(voice.global_sco.as_deref(), Some("; global score\n"));
    assert_eq!(voice.udo_code.as_deref(), Some(""));
    assert_eq!(load(&edited).project().unwrap().save_xml(), edited);
    let csd = doc.to_csd().unwrap();
    assert!(csd.contains("giTest init 0.5") && csd.contains("; global score"));
    assert!(doc.submit(operation(&doc, combined)).unwrap().is_none());
    let undone = doc.replay(&committed.inverse).unwrap();
    assert_eq!(doc.project().unwrap().save_xml(), original);
    doc.replay(&undone.inverse).unwrap();
    assert_eq!(doc.instrument_targets(), [voice]);
    assert_eq!(doc.project().unwrap().save_xml(), edited);
    let legacy = serde_json::json!({"target":id,"text":"; body"});
    let inverse = doc
        .edit(ProjectEdit {
            instrument: Some(serde_json::from_value(legacy).unwrap()),
            ..Default::default()
        })
        .unwrap();
    assert_eq!(
        serde_json::to_value(inverse.instrument).unwrap(),
        serde_json::json!({"target":id,"text":BODY})
    );
    assert_eq!(
        doc.instrument_targets()[0].comment.as_deref(),
        Some("two\tlines <&>\r\n ")
    );
}

#[test]
fn optional_edit_preserves_the_existing_wire_format() {
    let old = serde_json::json!({"title": null, "scoreText": "i1 0 1"});
    let edit: ProjectEdit = serde_json::from_value(old.clone()).unwrap();
    assert_eq!(serde_json::to_value(edit).unwrap(), old);
    assert!(
        serde_json::from_value::<ProjectEdit>(serde_json::json!({
            "instrument": {"target": "id", "text": "", "enabled": false}
        }))
        .is_err()
    );
    for invalid in [
        r#"{"instrument":["id","body"]}"#,
        r#"{"instrument":{"target":"id","text":"a","text":"b"}}"#,
        r#"{"instrument":{"target":"id"}}"#,
    ] {
        assert!(serde_json::from_str::<ProjectEdit>(invalid).is_err());
    }
    let voice = serde_json::to_value(&load(SINE).instrument_targets()[0]).unwrap();
    assert_eq!(voice["arrangementId"], "1");
}
