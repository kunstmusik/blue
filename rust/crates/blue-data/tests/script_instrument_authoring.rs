use blue_data::project::{
    ArrangementActionKind, ArrangementEdit, ChangeKind, EditError, HostReply, HostRequest,
    InstrumentClipboard, InstrumentEdit, InstrumentTarget, ProjectChange, ProjectDocument,
    ProjectEdit, ProjectOpcodeEdit, ProjectOpcodeStyle, ProjectOperation,
};

const XML: &str = include_str!("../../../fixtures/targets.blue");

fn load(xml: &str) -> ProjectDocument {
    let mut document = ProjectDocument::default();
    let report = document.load_xml(xml, "script instruments.blue", "script-authoring");
    assert!(report.ok, "{report:?}");
    document
}

fn save(document: &ProjectDocument) -> String {
    document.project().unwrap().checked_save_xml().unwrap()
}

fn row(document: &ProjectDocument, arrangement_id: &str) -> InstrumentTarget {
    document
        .instrument_targets()
        .into_iter()
        .find(|row| row.arrangement_id == arrangement_id)
        .unwrap()
}

fn arrangement(document: &ProjectDocument, edit: ArrangementEdit) -> ProjectOperation {
    ProjectOperation::Arrangement(document.arrangement_patch(edit))
}

fn apply(document: &mut ProjectDocument, edit: ArrangementEdit) -> ProjectChange {
    document
        .submit(arrangement(document, edit))
        .unwrap()
        .unwrap()
}

fn reject(document: &mut ProjectDocument, operation: ProjectOperation, expected: EditError) {
    let before = save(document);
    let state = document.history_state();
    let revision = document.revision();
    assert_eq!(document.submit(operation).unwrap_err(), expected);
    assert_eq!(save(document), before);
    assert_eq!(document.history_state(), state);
    assert_eq!(document.revision(), revision);
}

fn text(document: &ProjectDocument, target: &str, source: &str) -> ProjectOperation {
    let edit = ProjectEdit {
        instrument: Some(InstrumentEdit {
            target: target.into(),
            text: source.into(),
            comment: Some("Keep <text>\t and newlines\r\n".into()),
            global_orc: Some("giAuthoring init 2\n".into()),
            global_sco: Some("f 51 0 16 10 1".into()),
            ..Default::default()
        }),
        ..Default::default()
    };
    ProjectOperation::Text(document.patch(None, edit))
}

fn local(target: &str, edit: ProjectOpcodeEdit) -> ArrangementEdit {
    ArrangementEdit::Opcode {
        target: target.into(),
        edit,
    }
}

#[test]
fn create_and_edit_both_languages_without_a_host() {
    for (command, wire, default_name, prefix, source) in [
        (
            ArrangementEdit::AddPython {},
            "addPython",
            "PythonInstrument",
            '#',
            "raise Exception('compile only')\n",
        ),
        (
            ArrangementEdit::AddJavaScript {},
            "addJavaScript",
            "JavaScriptInstrument",
            '/',
            "throw new Error('compile only');\n",
        ),
    ] {
        let mut doc = load(XML);
        let original = save(&doc);
        let change = apply(&mut doc, command.clone());
        let added = row(&doc, "2");
        let ChangeKind::Arrangement(change_kind) = &change.kind else {
            panic!("{:?}", change.kind)
        };
        assert_eq!(change_kind.action, ArrangementActionKind::Add);
        assert_eq!(change_kind.target, added.id);
        assert_eq!(added.name, default_name);
        assert_eq!(added.kind, format!("blue.orchestra.{default_name}"));
        assert!(added.enabled);
        assert!(added.text.as_deref().unwrap().starts_with(prefix));
        assert!(
            added
                .text
                .as_deref()
                .unwrap()
                .contains("aout oscili 32000, 440, 1")
        );
        assert_eq!(added.comment.as_deref(), Some(""));
        assert_eq!(added.global_orc.as_deref(), Some(""));
        assert_eq!(added.global_sco.as_deref(), Some(""));
        assert_eq!(added.always_on, None);
        assert!(
            doc.instrument_opcode_state(&added.id)
                .unwrap()
                .opcodes
                .is_empty()
        );

        let encoded = serde_json::to_value(&command).unwrap();
        assert_eq!(encoded, serde_json::json!({"type": wire}));
        assert!(serde_json::from_value::<ArrangementEdit>(encoded).is_ok());
        assert!(
            serde_json::from_value::<ArrangementEdit>(
                serde_json::json!({"type": wire, "body": ""})
            )
            .is_err()
        );
        let redo = doc.replay(&change.inverse).unwrap();
        assert_eq!(save(&doc), original);
        doc.replay(&redo.inverse).unwrap();
        assert_eq!(row(&doc, "2"), added);

        let savepoint = doc.history_state();
        let before = save(&doc);
        let change = doc.submit(text(&doc, &added.id, source)).unwrap().unwrap();
        let edited = row(&doc, "2");
        assert_eq!(edited.id, added.id);
        assert_eq!(edited.text.as_deref(), Some(source));
        let authored = save(&doc);
        let redo = doc.replay(&change.inverse).unwrap();
        assert_eq!(doc.history_state(), savepoint);
        assert_eq!(save(&doc), before);
        let invalid = text(&doc, &added.id, "invalid XML \0");
        reject(&mut doc, invalid, EditError::InvalidProjectText);
        doc.replay(&redo.inverse).unwrap();
        let reopened = load(&authored);
        let mut copied = row(&reopened, "2");
        assert_ne!(copied.id, edited.id);
        copied.id.clone_from(&edited.id);
        assert_eq!(copied, edited);
        assert_eq!(save(&reopened), authored);
    }
}

#[test]
fn script_owners_accept_named_definitions_and_guard_unresolved_references() {
    for add in [
        ArrangementEdit::AddPython {},
        ArrangementEdit::AddJavaScript {},
    ] {
        let mut doc = load(XML);
        apply(&mut doc, add);
        let target = row(&doc, "2").id;
        let insert = ProjectOpcodeEdit::Insert {
            after: None,
            definitions: vec![blue_data::project::OpcodeDefinition {
                name: "LocalGain".into(),
                style: ProjectOpcodeStyle::Classic,
                inputs: "a".into(),
                out_types: "a".into(),
                code: "aIn xin\nxout aIn * 0.5".into(),
                comments: String::new(),
            }],
        };
        apply(&mut doc, local(&target, insert));
        let state = doc.instrument_opcode_state(&target).unwrap();
        let id = state.opcodes[0].id.clone();
        for edit in [
            ProjectOpcodeEdit::Edit {
                id: id.clone(),
                name: Some("Renamed".into()),
                inputs: None,
                out_types: None,
                code: None,
                comments: None,
            },
            ProjectOpcodeEdit::Remove { id },
        ] {
            let op = arrangement(&doc, local(&target, edit));
            reject(&mut doc, op, EditError::ProjectOpcodeUnresolvedReference);
        }
    }
}

#[test]
fn local_opcode_history_and_script_transfer_keep_owners_independent() {
    let mut doc = load(XML);
    apply(&mut doc, ArrangementEdit::AddPython {});
    let target = row(&doc, "2").id;
    doc.submit(text(&doc, &target, "instrument = 'out 0'\n"))
        .unwrap();
    apply(
        &mut doc,
        local(
            &target,
            ProjectOpcodeEdit::Add {
                style: ProjectOpcodeStyle::Modern,
                after: None,
            },
        ),
    );
    let before = save(&doc);
    let id = doc.instrument_opcode_state(&target).unwrap().opcodes[0]
        .id
        .clone();
    let edit = apply(
        &mut doc,
        local(
            &target,
            ProjectOpcodeEdit::Edit {
                id: id.clone(),
                name: None,
                inputs: None,
                out_types: None,
                code: Some("prints \"local code\\n\"".into()),
                comments: Some("Local UDO text".into()),
            },
        ),
    );
    let edited = save(&doc);
    let redo = doc.replay(&edit.inverse).unwrap();
    assert_eq!(save(&doc), before);
    doc.replay(&redo.inverse).unwrap();
    assert_eq!(save(&doc), edited);
    let source = doc
        .instrument_opcode_state(&target)
        .unwrap()
        .opcodes
        .remove(0);
    assert_eq!(id, source.id);
    assert_eq!(source.comments, "Local UDO text");

    let transfer = doc.copy_library_instrument(&target).unwrap();
    assert_eq!(doc.copy_instrument(&target).unwrap(), transfer);
    assert_eq!(
        InstrumentClipboard::from_library_xml(transfer.xml()).unwrap(),
        transfer
    );
    for file in [false, true] {
        let edit = if file {
            ArrangementEdit::ImportInstrument {
                insert_after: target.clone(),
                xml: transfer.xml().into(),
            }
        } else {
            ArrangementEdit::Paste {
                insert_after: None,
                clipboard: transfer.clone(),
            }
        };
        let copied = apply(&mut doc, edit);
        let new_target = row(&doc, "3").id;
        let mut definition = doc
            .instrument_opcode_state(&new_target)
            .unwrap()
            .opcodes
            .remove(0);
        assert_ne!(source.id, definition.id);
        definition.id.clone_from(&source.id);
        assert_eq!(definition, source);
        assert_eq!(doc.copy_library_instrument(&new_target).unwrap(), transfer);
        let saved = save(&doc);
        assert_eq!(save(&load(&saved)), saved);
        doc.replay(&copied.inverse).unwrap();
        assert_eq!(save(&doc), edited);
    }
    let bad = transfer.xml().replace(
        "giAuthoring init 2",
        "blueMixerOut \"Missing Bus\", aSignal",
    );
    let op = arrangement(
        &doc,
        ArrangementEdit::ImportInstrument {
            insert_after: target.clone(),
            xml: bad,
        },
    );
    reject(&mut doc, op, EditError::InvalidBsbChannel);
    let malformed = transfer
        .xml()
        .replace("</instrument>", "<unknown/></instrument>");
    let op = arrangement(
        &doc,
        ArrangementEdit::ImportInstrument {
            insert_after: target,
            xml: malformed,
        },
    );
    reject(&mut doc, op, EditError::InvalidInstrumentImport);
}

#[test]
fn alias_resolution_sees_generated_python_csound_and_preserves_script_source() {
    let study = include_str!("../../../fixtures/instrument-udos.blue");
    let source = "ToneGain = 1\ninstrument = \"aWet ToneGain aDry\"";
    for (kind, expected) in [
        ("PythonInstrument", "aWet uniqueUDO0 aDry"),
        ("JavaScriptInstrument", "aWet ToneGain aDry"),
    ] {
        let doc = load(&study.replace("GenericInstrument", kind).replace(
            "aDry poscil 0.2, 440\naWet ToneGain aDry\nouts aWet, aWet",
            source,
        ));
        let original = save(&doc);
        for disk in [false, true] {
            let mut calls = 0;
            let output = doc
                .compile_with_host(disk, &mut |request| {
                    let HostRequest::Script { code, .. } = request else {
                        panic!("unexpected runtime request")
                    };
                    assert_eq!(code, source);
                    calls += 1;
                    Ok(HostReply::Text {
                        text: "aWet ToneGain aDry".into(),
                    })
                })
                .unwrap();
            assert_eq!(calls, 1);
            assert!(output.contains(expected), "{kind}: {expected}");
            assert_eq!(save(&doc), original);
        }
    }
}

#[test]
fn compilation_uses_the_existing_explicit_runtime_boundary() {
    for (kind, language) in [
        ("PythonInstrument", "python"),
        ("JavaScriptInstrument", "javascript"),
    ] {
        let mut doc = load(&XML.replace("GenericInstrument", kind));
        let target = row(&doc, "1").id;
        let source = "Uninterpreted source\n";
        doc.submit(text(&doc, &target, source)).unwrap().unwrap();
        let before = save(&doc);
        let state = doc.history_state();
        let error = doc.to_disk_csd().unwrap_err();
        assert!(
            error.message.contains("requires an external runtime"),
            "{error}"
        );
        assert!(error.path.contains("instrumentAssignment"));

        for disk in [false, true] {
            let mut calls = vec![];
            let csd = doc
                .compile_with_host(disk, &mut |request| {
                    calls.push(request);
                    Ok(HostReply::Text {
                        text: "out 0.125".into(),
                    })
                })
                .unwrap();
            assert_eq!(
                calls,
                vec![HostRequest::Script {
                    language: language.into(),
                    phase: "instrument".into(),
                    code: source.into(),
                    duration: 0.,
                    command: None,
                }]
            );
            assert!(csd.contains("out 0.125"));
            assert!(csd.contains("giAuthoring init 2"));
            assert!(csd.contains("f 51 0 16 10 1"));
        }
        assert!(
            doc.compile_with_host(false, &mut |_| Err("runtime unavailable".into()))
                .unwrap_err()
                .message
                .contains("runtime unavailable")
        );
        assert_eq!(save(&doc), before);
        assert_eq!(doc.history_state(), state);
    }
}
