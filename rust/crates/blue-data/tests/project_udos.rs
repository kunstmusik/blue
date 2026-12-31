use blue_data::project::{
    ChangeKind, EditError, ProjectDocument, ProjectOpcodePatch, ProjectOpcodeState,
    ProjectOperation,
};

const XML: &str = include_str!("../../../fixtures/project-udos.blue");

fn loaded(xml: &str) -> ProjectDocument {
    let mut document = ProjectDocument::default();
    let report = document.load_xml(xml, "project-udos.blue", "udo");
    assert!(report.ok, "{report:?}");
    document
}

fn save(document: &ProjectDocument) -> String {
    document.project().unwrap().save_xml()
}

fn patch(state: &ProjectOpcodeState, index: usize) -> ProjectOpcodePatch {
    ProjectOpcodePatch {
        document: state.document.clone(),
        revision: state.revision,
        id: state.opcodes[index].id.clone(),
        code: None,
        comments: None,
    }
}

#[test]
fn overload_text_survives_history_and_canonical_reload() {
    let mut document = loaded(XML);
    let initial = document.project_opcode_state().unwrap();
    let classic = &initial.opcodes[0];
    let modern = &initial.opcodes[1];
    assert_eq!(initial.opcodes.len(), 2);
    assert_eq!(classic.name, "AdjustLevel");
    assert_eq!(classic.name, modern.name);
    assert_ne!(classic.id, modern.id);
    assert_eq!(
        (
            classic.style,
            classic.out_types.as_str(),
            classic.inputs.as_str()
        ),
        ("CLASSIC", "a", "ak")
    );
    assert_eq!(
        (
            modern.style,
            modern.out_types.as_str(),
            modern.inputs.as_str()
        ),
        ("MODERN", "k", "kLevel, kOffset")
    );
    let snapshot = document.clone();
    let saved_state = document.history_state();
    let original_xml = save(&document);
    let original_realtime = document.to_csd().unwrap();
    let original_disk = document.to_disk_csd().unwrap();

    let body = "\n\tkAdjusted = kLevel - kOffset\r\nxout kAdjusted  \n\n";
    let comments = "\tNew <notes> & 🎵\r\n\n";
    let edit = ProjectOpcodePatch {
        code: Some(body.into()),
        comments: Some(comments.into()),
        ..patch(&initial, 1)
    };
    assert_eq!(edit.label(), "Edit Project UDO");
    let committed = document
        .submit(ProjectOperation::ProjectOpcode(edit))
        .unwrap()
        .unwrap();
    assert_eq!(committed.kind, ChangeKind::ProjectOpcode);
    assert_eq!(committed.inverse.live_edit(), None);
    assert_ne!(document.history_state(), saved_state);
    let final_state = document.project_opcode_state().unwrap();
    let mut expected = initial.clone();
    expected.revision = 1;
    expected.opcodes[1].code = body.into();
    expected.opcodes[1].comments = comments.into();
    assert_eq!(final_state, expected);
    assert_eq!(snapshot.project_opcode_state().unwrap(), initial);

    let edited_xml = save(&document);
    for row in &final_state.opcodes {
        assert!(!edited_xml.contains(&row.id));
    }
    let realtime = document.to_csd().unwrap();
    let disk = document.to_disk_csd().unwrap();
    let old_body = "\n    kAdjusted = kLevel + kOffset\n    xout kAdjusted\nendop";
    let new_body = "\n\n    \tkAdjusted = kLevel - kOffset\r\n    xout kAdjusted  \nendop";
    for (before, after) in [(&original_realtime, &realtime), (&original_disk, &disk)] {
        assert!(before.contains(old_body));
        assert_eq!(*after, before.replace(old_body, new_body));
    }

    let redo = document.replay(&committed.inverse).unwrap();
    assert_eq!(redo.kind, ChangeKind::ProjectOpcode);
    assert_eq!(redo.inverse.live_edit(), None);
    assert_eq!(document.history_state(), saved_state);
    assert_eq!(document.revision(), 2);
    assert_eq!(
        document.project_opcode_state().unwrap().opcodes,
        initial.opcodes
    );
    assert_eq!(save(&document), original_xml);
    assert_eq!(document.to_csd().unwrap(), original_realtime);
    assert_eq!(document.to_disk_csd().unwrap(), original_disk);
    let undo = document.replay(&redo.inverse).unwrap();
    assert_eq!(undo.kind, ChangeKind::ProjectOpcode);
    assert_eq!(undo.inverse.live_edit(), None);
    assert_eq!(document.revision(), 3);
    assert_eq!(
        document.project_opcode_state().unwrap().opcodes,
        final_state.opcodes
    );
    assert_eq!(save(&document), edited_xml);

    let reloaded = loaded(&edited_xml);
    let mut state = reloaded.project_opcode_state().unwrap();
    assert_eq!(state.revision, 0);
    assert_ne!(state.document, final_state.document);
    for (row, original) in state.opcodes.iter_mut().zip(&final_state.opcodes) {
        assert_ne!(row.id, original.id);
        row.id.clone_from(&original.id);
    }
    assert_eq!(state.opcodes, final_state.opcodes);
    assert_eq!(save(&reloaded), edited_xml);
    assert_eq!(reloaded.to_csd().unwrap(), realtime);
    assert_eq!(reloaded.to_disk_csd().unwrap(), disk);
}

#[test]
fn rejections_and_no_ops_keep_redo_and_durable_content() {
    let mut document = loaded(XML);
    let initial = document.project_opcode_state().unwrap();
    let edit = ProjectOpcodePatch {
        comments: Some(String::new()),
        ..patch(&initial, 1)
    };
    let committed = document
        .submit(ProjectOperation::ProjectOpcode(edit.clone()))
        .unwrap()
        .unwrap();
    let cleared = &document.project_opcode_state().unwrap().opcodes[1];
    assert_eq!(cleared.code, initial.opcodes[1].code);
    assert!(cleared.comments.is_empty());
    let redo = document.replay(&committed.inverse).unwrap();
    let current = document.project_opcode_state().unwrap();
    let history_state = document.history_state();
    let xml = save(&document);
    let foreign = loaded(XML).project_opcode_state().unwrap();
    let base = patch(&current, 1);
    let changed = ProjectOpcodePatch {
        code: Some("xout 0".into()),
        ..base.clone()
    };
    let (prefix, _) = base.id.rsplit_once(':').unwrap();
    for (request, error) in [
        (base.clone(), EditError::EmptyProjectOpcodePatch),
        (edit, EditError::StaleRevision),
        (
            ProjectOpcodePatch {
                document: foreign.document.clone(),
                ..changed.clone()
            },
            EditError::WrongDocument,
        ),
        (
            ProjectOpcodePatch {
                id: foreign.opcodes[1].id.clone(),
                ..changed.clone()
            },
            EditError::InvalidProjectOpcodeTarget,
        ),
        (
            ProjectOpcodePatch {
                id: "AdjustLevel".into(),
                ..changed.clone()
            },
            EditError::InvalidProjectOpcodeTarget,
        ),
        (
            ProjectOpcodePatch {
                id: format!("{prefix}:{}", u64::MAX),
                ..changed.clone()
            },
            EditError::MissingProjectOpcodeTarget,
        ),
        (
            ProjectOpcodePatch {
                comments: Some("bad\0".into()),
                ..changed
            },
            EditError::InvalidProjectText,
        ),
    ] {
        assert_eq!(
            document
                .submit(ProjectOperation::ProjectOpcode(request))
                .unwrap_err(),
            error
        );
        assert_eq!(document.project_opcode_state().unwrap(), current);
        assert_eq!(document.history_state(), history_state);
        assert_eq!(save(&document), xml);
    }

    let unchanged = ProjectOpcodePatch {
        code: Some(current.opcodes[1].code.clone()),
        comments: Some(current.opcodes[1].comments.clone()),
        ..base
    };
    assert!(
        document
            .submit(ProjectOperation::ProjectOpcode(unchanged))
            .unwrap()
            .is_none()
    );
    assert_eq!(document.project_opcode_state().unwrap(), current);
    assert_eq!(document.history_state(), history_state);
    assert_eq!(save(&document), xml);
    document.replay(&redo.inverse).unwrap();
    assert!(
        document.project_opcode_state().unwrap().opcodes[1]
            .comments
            .is_empty()
    );
}

#[test]
fn embedded_opcodes_belong_to_their_instrument() {
    let embedded = r#"<arrangement>
      <instrumentAssignment arrangementId="1" isEnabled="false">
        <instrument type="blue.orchestra.GenericInstrument">
          <name>A voice</name>
          <opcodeList><udo>
            <opcodeName>AdjustLevel</opcodeName>
            <outTypes>a</outTypes>
            <inTypes>ak</inTypes>
            <codeBody>embedded body</codeBody>
            <comments>embedded comments</comments>
          </udo></opcodeList>
        </instrument>
      </instrumentAssignment>
    </arrangement>"#;
    assert!(ProjectDocument::default().project_opcode_state().is_none());
    let xml = XML.replace("<arrangement/>", embedded);
    let (before, tail) = xml.split_once("<opcodeList>").unwrap();
    let (_, after) = tail.split_once("</opcodeList>").unwrap();
    let empty = loaded(&format!("{before}{after}"));
    assert!(empty.project_opcode_state().unwrap().opcodes.is_empty());

    let mut document = loaded(&xml);
    let instrument = document.instrument_targets();
    assert!(
        instrument[0]
            .udo_code
            .as_ref()
            .unwrap()
            .contains("embedded body")
    );
    let state = document.project_opcode_state().unwrap();
    assert_eq!(state.opcodes.len(), 2);
    let edited = ProjectOpcodePatch {
        code: Some(String::new()),
        ..patch(&state, 0)
    };
    document
        .submit(ProjectOperation::ProjectOpcode(edited))
        .unwrap()
        .unwrap();
    assert!(
        document.project_opcode_state().unwrap().opcodes[0]
            .code
            .is_empty()
    );
    assert_eq!(document.instrument_targets(), instrument);
    let reloaded = loaded(&save(&document));
    let reloaded_instrument = &reloaded.instrument_targets()[0];
    assert_eq!(reloaded_instrument.udo_code, instrument[0].udo_code);
    assert!(save(&reloaded).contains("<comments>embedded comments</comments>"));
}

#[test]
fn wire_patch_requires_named_non_null_text_fields() {
    let valid = r#"{"document":"doc","revision":2,"id":"target","code":""}"#;
    let patch = serde_json::from_str::<ProjectOpcodePatch>(valid).unwrap();
    assert_eq!(patch.code.as_deref(), Some(""));
    assert_eq!(patch.comments, None);
    assert_eq!(serde_json::to_string(&patch).unwrap(), valid);
    for invalid in [
        r#"["doc",2,"target","text"]"#,
        r#"{"document":"doc","revision":2,"id":"target"}"#,
        r#"{"document":"doc","revision":2,"id":"target","code":null,"comments":""}"#,
        r#"{"document":"doc","revision":2,"id":"target","code":"","comments":null}"#,
        r#"{"document":"doc","revision":2,"id":"target","code":2}"#,
        r#"{"document":"doc","revision":2,"id":"target","code":"","code":"text"}"#,
        r#"{"document":"doc","revision":2,"id":"target","comments":"","name":"other"}"#,
    ] {
        assert!(
            serde_json::from_str::<ProjectOpcodePatch>(invalid).is_err(),
            "{invalid}"
        );
    }
}
