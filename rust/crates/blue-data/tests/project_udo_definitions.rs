use blue_data::project::{
    ChangeKind, EditError, ProjectChange, ProjectDocument, ProjectOpcodeDefinitionPatch,
    ProjectOpcodeEdit, ProjectOpcodeSnapshot, ProjectOpcodeStyle, ProjectOperation,
};

const XML: &str = include_str!("../../../fixtures/project-udos.blue");

fn loaded(xml: &str) -> ProjectDocument {
    let mut document = ProjectDocument::default();
    let report = document.load_xml(xml, "project-udos.blue", "udo");
    assert!(report.ok, "{report:?}");
    document
}

fn rows(document: &ProjectDocument) -> Vec<ProjectOpcodeSnapshot> {
    document.project_opcode_state().unwrap().opcodes
}

fn command(document: &ProjectDocument, edit: ProjectOpcodeEdit) -> ProjectOperation {
    let state = document.project_opcode_state().unwrap();
    ProjectOperation::ProjectOpcodeDefinition(ProjectOpcodeDefinitionPatch {
        document: state.document,
        revision: state.revision,
        edit,
    })
}

fn apply(
    document: &mut ProjectDocument,
    edit: ProjectOpcodeEdit,
) -> Result<Option<ProjectChange>, EditError> {
    document.submit(command(document, edit))
}

fn rename(id: &str, name: &str) -> ProjectOpcodeEdit {
    ProjectOpcodeEdit::Edit {
        id: id.into(),
        name: Some(name.into()),
        inputs: None,
        out_types: None,
        code: None,
        comments: None,
    }
}

fn edit_signature(id: &str, inputs: &str, out_types: &str) -> ProjectOpcodeEdit {
    ProjectOpcodeEdit::Edit {
        id: id.into(),
        name: None,
        inputs: Some(inputs.into()),
        out_types: Some(out_types.into()),
        code: None,
        comments: None,
    }
}

#[test]
fn add_copy_move_remove_and_replay_keep_keys_and_authored_order() {
    let mut document = loaded(XML);
    let saved = document.history_state();
    let original = rows(&document);
    let initial_xml = document.project().unwrap().save_xml();
    let added = apply(
        &mut document,
        ProjectOpcodeEdit::Add {
            style: ProjectOpcodeStyle::Classic,
            after: Some(original[0].id.clone()),
        },
    )
    .unwrap()
    .unwrap();
    assert_eq!(added.kind, ChangeKind::ProjectOpcode);
    assert_eq!(added.inverse.live_edit(), None);
    let new = rows(&document)[1].clone();
    assert_eq!(new.name, "newOpcode");
    assert_eq!(
        (new.style, new.inputs.as_str(), new.out_types.as_str()),
        ("CLASSIC", "0", "0")
    );

    let copied = apply(
        &mut document,
        ProjectOpcodeEdit::Duplicate {
            id: original[1].id.clone(),
        },
    )
    .unwrap()
    .unwrap();
    let copy = rows(&document)[3].clone();
    assert_eq!(copy.name, "AdjustLevelCopy");
    assert_ne!(copy.id, original[1].id);
    assert_eq!(copy.code, original[1].code);
    assert_eq!(copy.comments, original[1].comments);
    let moved = apply(
        &mut document,
        ProjectOpcodeEdit::Move {
            id: copy.id.clone(),
            to: 0,
        },
    )
    .unwrap()
    .unwrap();
    let moved_rows = vec![
        copy.clone(),
        original[0].clone(),
        new.clone(),
        original[1].clone(),
    ];
    assert_eq!(rows(&document), moved_rows);
    let moved_csd = document.to_csd().unwrap();
    assert!(
        moved_csd.find("opcode AdjustLevelCopy").unwrap()
            < moved_csd.find("opcode AdjustLevel,").unwrap()
    );

    let removed = apply(
        &mut document,
        ProjectOpcodeEdit::Remove {
            id: copy.id.clone(),
        },
    )
    .unwrap()
    .unwrap();
    assert_eq!(rows(&document), moved_rows[1..]);
    assert_eq!(
        apply(&mut document, rename(&copy.id, "Detached")).unwrap_err(),
        EditError::MissingProjectOpcodeTarget
    );

    let redo_remove = document.replay(&removed.inverse).unwrap();
    assert_eq!(rows(&document), moved_rows);
    let redo_move = document.replay(&moved.inverse).unwrap();
    assert_eq!(rows(&document)[3], copy);
    let redo_copy = document.replay(&copied.inverse).unwrap();
    let redo_add = document.replay(&added.inverse).unwrap();
    assert_eq!(document.history_state(), saved);
    assert_eq!(rows(&document), original);
    assert_eq!(document.project().unwrap().save_xml(), initial_xml);

    document.replay(&redo_add.inverse).unwrap();
    document.replay(&redo_copy.inverse).unwrap();
    document.replay(&redo_move.inverse).unwrap();
    document.replay(&redo_remove.inverse).unwrap();
    assert_eq!(rows(&document), moved_rows[1..]);
    assert_eq!(document.revision(), 12);

    let xml = document.project().unwrap().save_xml();
    let reloaded = loaded(&xml);
    assert_eq!(reloaded.project().unwrap().save_xml(), xml);
    assert_eq!(reloaded.to_csd().unwrap(), document.to_csd().unwrap());
    for (mut loaded, current) in rows(&reloaded).into_iter().zip(rows(&document)) {
        assert_ne!(loaded.id, current.id);
        loaded.id.clone_from(&current.id);
        assert_eq!(loaded, current);
    }

    // A new branch after the removal cannot re-use that incarnation.
    apply(
        &mut document,
        ProjectOpcodeEdit::Duplicate {
            id: original[1].id.clone(),
        },
    )
    .unwrap()
    .unwrap();
    assert_eq!(rows(&document)[3].name, copy.name);
    assert_ne!(rows(&document)[3].id, copy.id);
}

#[test]
fn combined_edits_preserve_overloads_and_reject_equal_types_across_styles() {
    let mut document = loaded(XML);
    let original = rows(&document);
    let id = original[1].id.clone();
    let saved = document.history_state();
    let xml = document.project().unwrap().save_xml();
    for (edit, error) in [
        (rename(&id, "bad-name"), EditError::InvalidProjectOpcodeName),
        (
            edit_signature(&id, "aInput, level:k = 0.5", "(a)"),
            EditError::DuplicateProjectOpcodeSignature,
        ),
        (
            edit_signature(&id, "kValue:", "k"),
            EditError::InvalidProjectOpcodeSignature,
        ),
        (
            edit_signature(&id, "kLevel, kOffset = 0 //", "k"),
            EditError::InvalidProjectOpcodeSignature,
        ),
        (
            edit_signature(&id, "kLevel, kOffset = 0 /* unfinished", "k"),
            EditError::InvalidProjectOpcodeSignature,
        ),
        (
            edit_signature(&id, "kValue", "k\nendop"),
            EditError::InvalidProjectOpcodeSignature,
        ),
        (
            ProjectOpcodeEdit::Move {
                id: id.clone(),
                to: 2,
            },
            EditError::InvalidProjectOpcodePosition,
        ),
        (
            ProjectOpcodeEdit::Edit {
                id: id.clone(),
                name: Some("Valid".into()),
                inputs: Some("kValue".into()),
                out_types: None,
                code: Some("xout kValue".into()),
                comments: Some("bad\0".into()),
            },
            EditError::InvalidProjectText,
        ),
    ] {
        assert_eq!(apply(&mut document, edit).unwrap_err(), error);
        assert_eq!(document.history_state(), saved);
        assert_eq!(document.revision(), 0);
        assert_eq!(document.project().unwrap().save_xml(), xml);
    }

    let edit = ProjectOpcodeEdit::Edit {
        id: id.clone(),
        name: Some("MakePair".into()),
        inputs: Some("kValue, samples:a[], kDefault = max(1, 2)".into()),
        out_types: Some("(k, a[])".into()),
        code: Some("xout kValue, samples".into()),
        comments: Some("Keep the left channel".into()),
    };
    let stale = command(&document, edit.clone());
    let applied = apply(&mut document, edit.clone()).unwrap().unwrap();
    let changed = rows(&document);
    assert_eq!(changed[0], original[0]);
    assert_eq!(changed[1].id, id);
    assert_eq!(changed[1].comments, "Keep the left channel");
    assert!(
        document
            .to_csd()
            .unwrap()
            .contains("opcode MakePair(kValue, samples:a[], kDefault = max(1, 2)):(k,a[])")
    );
    assert_eq!(
        document.submit(stale).unwrap_err(),
        EditError::StaleRevision
    );
    let redo = document.replay(&applied.inverse).unwrap();
    assert_eq!(rows(&document), original);
    assert_eq!(document.history_state(), saved);

    assert!(
        apply(&mut document, rename(&id, "AdjustLevel"))
            .unwrap()
            .is_none()
    );
    assert_eq!(
        apply(&mut document, rename(&id, "bad-name")).unwrap_err(),
        EditError::InvalidProjectOpcodeName
    );
    document.replay(&redo.inverse).unwrap();
    assert_eq!(rows(&document), changed);
    assert_eq!(document.revision(), 3);
    assert!(apply(&mut document, edit).unwrap().is_none());
    let quoted = r#"SUrl = "https://example.invalid/" "#.trim();
    apply(&mut document, edit_signature(&id, quoted, "k"))
        .unwrap()
        .unwrap();
    assert_eq!(rows(&document)[1].inputs, quoted);
    let optional = "kLevel, offset:O, second:P, blend:V, nearest:J, octaves:p";
    apply(&mut document, edit_signature(&id, optional, "k"))
        .unwrap()
        .unwrap();
    assert_eq!(rows(&document)[1].inputs, optional);
}

#[test]
fn guards_calls_in_authored_code_but_allows_comments_strings_and_equal_types() {
    fn instrument(code: &str) -> String {
        XML.replace("<arrangement/>", &format!(
            "<arrangement><instrumentAssignment arrangementId=\"1\" isEnabled=\"true\"><instrument type=\"blue.orchestra.GenericInstrument\"><instrumentText>{code}</instrumentText></instrument></instrumentAssignment></arrangement>"
        ))
    }

    let mut document = loaded(&instrument(
        "kResult = AdjustLevel:k(3, 2)\naOut AdjustLevel aSignal, kGain",
    ));
    let id = rows(&document)[1].id.clone();
    for edit in [
        rename(&id, "Another"),
        edit_signature(&id, "kLevel", "k"),
        ProjectOpcodeEdit::Remove { id: id.clone() },
    ] {
        let before = document.project().unwrap().save_xml();
        assert_eq!(
            apply(&mut document, edit).unwrap_err(),
            EditError::ProjectOpcodeReferenced
        );
        assert_eq!(document.project().unwrap().save_xml(), before);
        assert_eq!(document.revision(), 0);
    }
    assert!(
        apply(
            &mut document,
            edit_signature(&id, "kLeft, right:k = 0", "(k)")
        )
        .unwrap()
        .is_some()
    );

    let mut harmless = loaded(&instrument(
        "prints \"AdjustLevel\"\n/* AdjustLevel(0, 0) */\n; AdjustLevel",
    ));
    let id = rows(&harmless)[1].id.clone();
    assert!(
        apply(&mut harmless, rename(&id, "Another"))
            .unwrap()
            .is_some()
    );

    let mut unresolved = loaded(&instrument("#include \"external.orc\""));
    let id = rows(&unresolved)[1].id.clone();
    assert_eq!(
        apply(&mut unresolved, rename(&id, "Another")).unwrap_err(),
        EditError::ProjectOpcodeUnresolvedReference
    );
}

#[test]
fn wire_commands_have_named_non_null_fields_and_no_restore_variant() {
    let minimal = r#"{"document":"doc","revision":0,"edit":{"kind":"add"}}"#;
    let patch = serde_json::from_str::<ProjectOpcodeDefinitionPatch>(minimal).unwrap();
    assert_eq!(patch.label(), "Add Project UDO");
    assert_eq!(
        patch.edit,
        ProjectOpcodeEdit::Add {
            style: ProjectOpcodeStyle::Modern,
            after: None
        }
    );
    let formatted =
        r#"{"document":"doc","revision":0,"edit":{"kind":"edit","id":"target","outTypes":"a"}}"#;
    let patch = serde_json::from_str::<ProjectOpcodeDefinitionPatch>(formatted).unwrap();
    assert_eq!(serde_json::to_string(&patch).unwrap(), formatted);
    for invalid in [
        r#"["doc",0,{"kind":"add"}]"#,
        r#"{"document":"doc","revision":0,"edit":["add"]}"#,
        r#"{"document":"doc","revision":0,"edit":{"kind":"add","after":null}}"#,
        r#"{"document":"doc","revision":0,"edit":{"kind":"add","style":{"MODERN":null}}}"#,
        r#"{"document":"doc","revision":0,"edit":{"kind":"add","style":"modern"}}"#,
        r#"{"document":"doc","revision":0,"edit":{"kind":"edit","id":"target","code":null}}"#,
        r#"{"document":"doc","revision":0,"edit":{"kind":"edit","id":"target","style":"CLASSIC"}}"#,
        r#"{"document":"doc","revision":0,"edit":{"kind":"edit","id":"target","out_types":"a"}}"#,
        r#"{"document":"doc","revision":0,"edit":{"kind":"move","id":"target","to":-1}}"#,
        r#"{"document":"doc","revision":0,"edit":{"kind":"restore","id":"target"}}"#,
    ] {
        assert!(
            serde_json::from_str::<ProjectOpcodeDefinitionPatch>(invalid).is_err(),
            "{invalid}"
        );
    }
}

#[test]
fn trimmed_names_and_removed_defaults_protect_callers_and_redo() {
    let xml = XML
        .replace("<opcodeName>AdjustLevel</opcodeName>", "<opcodeName> AdjustLevel </opcodeName>")
        .replace("kLevel, kOffset</inputArguments>", "kLevel, kOffset = 0</inputArguments>")
        .replace("<arrangement/>", "<globalOrcSco><globalOrc>kResult = AdjustLevel:k(3)</globalOrc></globalOrcSco><arrangement/>");
    let mut document = loaded(&xml);
    let id = rows(&document)[1].id.clone();
    let committed = apply(
        &mut document,
        ProjectOpcodeEdit::Edit {
            id: id.clone(),
            name: Some("AdjustLevel".into()),
            inputs: None,
            out_types: None,
            code: None,
            comments: Some("A revised note.".into()),
        },
    )
    .unwrap()
    .unwrap();
    assert_eq!(rows(&document)[1].name, " AdjustLevel ");
    let redo = document.replay(&committed.inverse).unwrap();
    let saved = document.history_state();
    let revision = document.revision();
    let saved_xml = document.project().unwrap().save_xml();

    for (edit, expected) in [
        (rename(&id, "_NewName"), EditError::ProjectOpcodeReferenced),
        (
            edit_signature(&id, "kLevel, kOffset", "k"),
            EditError::ProjectOpcodeReferenced,
        ),
        (
            ProjectOpcodeEdit::Remove { id: id.clone() },
            EditError::ProjectOpcodeReferenced,
        ),
        (
            edit_signature(&id, "aLevel, kOffset = 0", "a"),
            EditError::DuplicateProjectOpcodeSignature,
        ),
    ] {
        assert_eq!(apply(&mut document, edit).unwrap_err(), expected);
        assert_eq!(document.history_state(), saved);
        assert_eq!(document.revision(), revision);
        assert_eq!(document.project().unwrap().save_xml(), saved_xml);
    }
    document.replay(&redo.inverse).unwrap();
    assert_eq!(rows(&document)[1].comments, "A revised note.");

    let xml = XML.replace("AdjustLevel", " newOpcode ");
    let mut document = loaded(&xml);
    apply(
        &mut document,
        ProjectOpcodeEdit::Add {
            style: ProjectOpcodeStyle::default(),
            after: None,
        },
    )
    .unwrap()
    .unwrap();
    assert_eq!(rows(&document)[2].name, "newOpcode2");
}

#[test]
fn declaration_cannot_cross_a_caller_in_either_direction() {
    let xml = XML.replacen("AdjustLevel", "First", 1).replace(
        "kAdjusted = kLevel + kOffset",
        "aAdjusted = First:a(aInput, kOffset)\nkAdjusted = kLevel + kOffset",
    );
    let mut document = loaded(&xml);
    let original = rows(&document);
    for (id, to) in [(&original[0].id, 1), (&original[1].id, 0)] {
        assert_eq!(
            apply(
                &mut document,
                ProjectOpcodeEdit::Move { id: id.clone(), to }
            )
            .unwrap_err(),
            EditError::ProjectOpcodeReferenced
        );
        assert_eq!(document.revision(), 0);
        assert_eq!(rows(&document), original);
    }
}

#[test]
fn dynamic_opcode_lookup_makes_destructive_changes_unresolved() {
    let xml = XML.replace("<arrangement/>", "<globalOrcSco><globalOrc>definition:OpcodeDef = opcoderef(\"AdjustLevel\")</globalOrc></globalOrcSco><arrangement/>");
    let mut document = loaded(&xml);
    let id = rows(&document)[1].id.clone();
    assert_eq!(
        apply(&mut document, rename(&id, "Another")).unwrap_err(),
        EditError::ProjectOpcodeUnresolvedReference
    );
    assert_eq!(document.revision(), 0);
}

#[test]
fn quoted_classic_types_still_conflict_with_a_modern_overload() {
    let xml = XML.replace(">ak<", ">\"ak\"<").replace(">a<", ">\"a\"<");
    let mut doc = loaded(&xml);
    let before = rows(&doc);
    assert_eq!(before[0].inputs, "\"ak\"");
    assert_eq!(before[0].out_types, "\"a\"");
    let duplicate = edit_signature(&before[1].id, "aSignal, kGain", "a");
    assert_eq!(
        apply(&mut doc, duplicate).unwrap_err(),
        EditError::DuplicateProjectOpcodeSignature
    );
    assert_eq!(rows(&doc), before);
    assert_eq!(doc.revision(), 0);
}

fn group_fixture(definitions: &[(&str, &str)]) -> ProjectDocument {
    let rows = definitions.iter().map(|(name, body)| format!(
        "<udo><style>CLASSIC</style><opcodeName>{name}</opcodeName><outTypes>k</outTypes><inTypes>0</inTypes><codeBody>{body}</codeBody></udo>"
    )).collect::<String>();
    loaded(&format!(
        "<blueData><opcodeList>{rows}</opcodeList><score/></blueData>"
    ))
}

#[test]
fn grouped_opcode_moves_preserve_internal_order_and_replay_all_keys() {
    use blue_data::project::ProjectOpcodeMoveDirection::{Down, Up};
    let mut document = group_fixture(&[
        ("First", "xout 1"),
        ("Helper", "xout 2"),
        ("Caller", "kValue Helper\nxout kValue"),
        ("Gap", "xout 3"),
        ("Last", "xout 4"),
    ]);
    let original = rows(&document);
    let ids = vec![original[2].id.clone(), original[1].id.clone()];
    let moved = apply(
        &mut document,
        ProjectOpcodeEdit::MoveMany { ids, direction: Up },
    )
    .unwrap()
    .unwrap();
    assert_eq!(
        rows(&document),
        [
            original[1].clone(),
            original[2].clone(),
            original[0].clone(),
            original[3].clone(),
            original[4].clone()
        ]
    );
    let changed = rows(&document);
    let revision = document.revision();
    assert!(
        apply(
            &mut document,
            ProjectOpcodeEdit::MoveMany {
                ids: vec![original[1].id.clone(), original[4].id.clone()],
                direction: Down,
            }
        )
        .unwrap()
        .is_none()
    );
    assert_eq!(document.revision(), revision);
    let undone = document.replay(&moved.inverse).unwrap();
    assert_eq!(rows(&document), original);
    document.replay(&undone.inverse).unwrap();
    assert_eq!(rows(&document), changed);
}

#[test]
fn grouped_opcode_removal_checks_only_surviving_callers_and_restores_sparse_rows() {
    let definitions = [
        ("Helper", "xout 2"),
        ("Unrelated", "xout 1"),
        ("Caller", "kValue Helper\nxout kValue"),
        ("Last", "xout 4"),
    ];
    let mut document = group_fixture(&definitions);
    let original = rows(&document);
    let original_xml = document.project().unwrap().save_xml();
    let revision = document.revision();
    assert!(matches!(
        apply(
            &mut document,
            ProjectOpcodeEdit::RemoveMany {
                ids: vec![original[0].id.clone(), original[3].id.clone()],
            }
        ),
        Err(EditError::ProjectOpcodeReferenced)
    ));
    for ids in [
        vec![],
        vec![original[0].id.clone(), original[0].id.clone()],
        vec!["unknown".into()],
    ] {
        assert!(apply(&mut document, ProjectOpcodeEdit::RemoveMany { ids }).is_err());
    }
    assert_eq!(document.revision(), revision);
    assert_eq!(document.project().unwrap().save_xml(), original_xml);
    let removed = apply(
        &mut document,
        ProjectOpcodeEdit::RemoveMany {
            ids: vec![original[2].id.clone(), original[0].id.clone()],
        },
    )
    .unwrap()
    .unwrap();
    let remaining = [original[1].clone(), original[3].clone()];
    assert_eq!(rows(&document), remaining);
    let undone = document.replay(&removed.inverse).unwrap();
    assert_eq!(rows(&document), original);
    assert_eq!(document.project().unwrap().save_xml(), original_xml);
    document.replay(&undone.inverse).unwrap();
    assert_eq!(rows(&document), remaining);
}

#[test]
fn grouped_opcode_wire_uses_named_ids_and_lowercase_directions() {
    use blue_data::project::ProjectOpcodeMoveDirection::Down;
    use serde_json::{from_value, json, to_value};
    let ids = vec!["first".to_owned(), "second".to_owned()];
    let edit = ProjectOpcodeEdit::MoveMany {
        ids: ids.clone(),
        direction: Down,
    };
    let wire = json!({"kind":"moveMany", "ids":["first", "second"], "direction":"down"});
    assert_eq!(to_value(&edit).unwrap(), wire);
    assert_eq!(from_value::<ProjectOpcodeEdit>(wire).unwrap(), edit);
    let remove = ProjectOpcodeEdit::RemoveMany { ids };
    let wire = json!({"kind":"removeMany", "ids":["first", "second"]});
    assert_eq!(to_value(&remove).unwrap(), wire);
    assert_eq!(from_value::<ProjectOpcodeEdit>(wire).unwrap(), remove);
    assert!(
        from_value::<ProjectOpcodeEdit>(
            json!({"kind":"moveMany", "ids":["first"], "direction":"UP"})
        )
        .is_err()
    );
    assert!(from_value::<ProjectOpcodeEdit>(json!({"kind":"removeMany", "ids":"first"})).is_err());
}
