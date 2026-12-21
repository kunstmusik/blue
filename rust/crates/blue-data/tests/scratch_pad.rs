use blue_data::project::{
    ChangeKind, EditError, ProjectDocument, ProjectOperation, ScratchPadEdit, ScratchPadPatch,
};

const SINE: &str = include_str!("../../../fixtures/sine.blue");

fn open(xml: &str, namespace: &str) -> ProjectDocument {
    let mut document = ProjectDocument::default();
    let report = document.load_xml(xml, "scratch.blue", namespace);
    assert!(report.ok, "{:?}", report.diagnostics);
    document
}

#[test]
fn scratch_pad_preserves_text_and_wrap_through_history_and_xml() {
    let mut document = open(SINE, "notes");
    let csd = document.to_csd().unwrap();
    let disk = document.to_disk_csd().unwrap();
    let before = document.scratch_pad().unwrap();
    assert!(before.word_wrap_enabled);
    assert!(before.text.is_empty());
    let initial = document.history_state();
    let notes = "  演奏 <take & compare>\n\t🎵\r\n ";
    let edit = document.scratch_pad_patch(ScratchPadEdit {
        text: Some(notes.into()),
        word_wrap_enabled: Some(false),
    });
    let change = document
        .submit(ProjectOperation::ScratchPad(edit.clone()))
        .unwrap()
        .unwrap();
    assert_eq!(change.kind, ChangeKind::ScratchPad);
    assert_eq!(document.revision(), 1);
    assert_eq!(document.scratch_pad().unwrap().text, notes);
    assert!(!document.scratch_pad().unwrap().word_wrap_enabled);
    let committed = document.history_state();
    let saved = document.project().unwrap().save_xml();
    let reopened = open(&saved, "notes-reopen");
    assert_eq!(document.scratch_pad(), reopened.scratch_pad());
    assert_eq!(reopened.project().unwrap().save_xml(), saved);
    assert_eq!(document.to_csd().unwrap(), csd);
    assert_eq!(document.to_disk_csd().unwrap(), disk);

    let redo = document.replay(&change.inverse).unwrap();
    assert_eq!(document.history_state(), initial);
    assert_eq!(document.revision(), 2);
    assert!(document.scratch_pad().unwrap().word_wrap_enabled);
    assert!(document.scratch_pad().unwrap().text.is_empty());
    assert_eq!(
        document
            .submit(ProjectOperation::ScratchPad(edit))
            .unwrap_err(),
        EditError::StaleRevision
    );

    let no_change = document.scratch_pad_patch(ScratchPadEdit {
        text: Some(String::new()),
        word_wrap_enabled: Some(true),
    });
    assert!(
        document
            .submit(ProjectOperation::ScratchPad(no_change))
            .unwrap()
            .is_none()
    );
    let invalid = document.scratch_pad_patch(ScratchPadEdit {
        text: Some("bad\0text".into()),
        word_wrap_enabled: Some(false),
    });
    assert_eq!(
        document
            .submit(ProjectOperation::ScratchPad(invalid))
            .unwrap_err(),
        EditError::InvalidProjectText
    );
    assert_eq!(document.revision(), 2);
    assert_eq!(document.history_state(), initial);
    assert!(document.scratch_pad().unwrap().word_wrap_enabled);
    document.replay(&redo.inverse).unwrap();
    assert_eq!(document.revision(), 3);
    assert_eq!(document.history_state(), committed);
    assert_eq!(document.project().unwrap().save_xml(), saved);
}

#[test]
fn scratch_pad_requires_a_loaded_project_and_named_typed_fields() {
    let mut document = ProjectDocument::default();
    assert_eq!(document.scratch_pad().unwrap_err(), EditError::NoProject);
    let patch = document.scratch_pad_patch(ScratchPadEdit::default());
    assert_eq!(
        document
            .submit(ProjectOperation::ScratchPad(patch))
            .unwrap_err(),
        EditError::NoProject
    );
    let mut other = open(SINE, "other");
    let patch = open(SINE, "notes").scratch_pad_patch(ScratchPadEdit::default());
    assert_eq!(
        other
            .submit(ProjectOperation::ScratchPad(patch))
            .unwrap_err(),
        EditError::WrongDocument
    );

    for edit in [
        r#"["notes",false]"#,
        r#"{"text":null}"#,
        r#"{"wordWrapEnabled":null}"#,
        r#"{"wordWrapEnabled":"false"}"#,
        r#"{"text":{},"wordWrapEnabled":false}"#,
        r#"{"word_wrap_enabled":false}"#,
    ] {
        let wire = format!(r#"{{"document":"sample","revision":0,"edit":{edit}}}"#);
        assert!(
            serde_json::from_str::<ScratchPadPatch>(&wire).is_err(),
            "{wire}"
        );
    }
    let parsed = serde_json::from_str::<ScratchPadPatch>(
        r#"{"document":"sample","revision":0,"edit":{"text":"","wordWrapEnabled":false}}"#,
    )
    .unwrap();
    assert_eq!(parsed.edit.text.as_deref(), Some(""));
    assert_eq!(parsed.edit.word_wrap_enabled, Some(false));
}
