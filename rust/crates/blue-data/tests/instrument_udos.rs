use blue_data::project::{
    ArrangementActionKind, ArrangementChange, ArrangementEdit, ChangeKind, EditError,
    ProjectChange, ProjectDocument, ProjectOpcodeEdit, ProjectOpcodeSnapshot, ProjectOpcodeStyle,
    ProjectOperation,
};

const XML: &str = include_str!("../../../fixtures/instrument-udos.blue");

fn load(xml: &str) -> ProjectDocument {
    let mut document = ProjectDocument::default();
    let report = document.load_xml(xml, "instrument-udos.blue", "instrument-udos");
    assert!(report.ok, "{report:?}");
    document
}

fn owner(document: &ProjectDocument, number: &str) -> String {
    document
        .instrument_targets()
        .into_iter()
        .find(|target| target.arrangement_id == number)
        .unwrap()
        .id
}

fn definitions(document: &ProjectDocument, target: &str) -> Vec<ProjectOpcodeSnapshot> {
    document.instrument_opcode_state(target).unwrap().opcodes
}

fn save(document: &ProjectDocument) -> String {
    document.project().unwrap().checked_save_xml().unwrap()
}

fn command(document: &ProjectDocument, op: ArrangementEdit) -> ProjectOperation {
    ProjectOperation::Arrangement(document.arrangement_patch(op))
}

fn apply(document: &mut ProjectDocument, op: ArrangementEdit) -> ProjectChange {
    document.submit(command(document, op)).unwrap().unwrap()
}

fn local(target: &str, edit: ProjectOpcodeEdit) -> ArrangementEdit {
    ArrangementEdit::Opcode {
        target: target.into(),
        edit,
    }
}

fn text(id: &str, code: &str) -> ProjectOpcodeEdit {
    ProjectOpcodeEdit::Edit {
        id: id.into(),
        name: None,
        inputs: None,
        out_types: None,
        code: Some(code.into()),
        comments: Some("Edited local definition.".into()),
    }
}

fn rejects(document: &mut ProjectDocument, op: ProjectOperation, error: EditError) {
    let history = document.history_state();
    let before = save(document);
    let revision = document.revision();
    let csd = document.to_disk_csd().unwrap();
    assert_eq!(document.submit(op).unwrap_err(), error);
    assert_eq!(document.history_state(), history);
    assert_eq!(document.revision(), revision);
    assert_eq!(save(document), before);
    assert_eq!(document.to_disk_csd().unwrap(), csd);
}

#[test]
fn edits_leave_project_other_owner_and_bsb_controls_intact() {
    let mut document = load(XML);
    let generic = owner(&document, "1");
    let bsb = owner(&document, "2");
    let original = save(&document);
    let original_state = document.history_state();
    let global = document.project_opcode_state().unwrap().opcodes;
    let generic_udos = definitions(&document, &generic);
    let bsb_udos = definitions(&document, &bsb);
    let bsb_interface = document.bsb_interface(&bsb).unwrap();
    assert_ne!(global[0].id, generic_udos[0].id);
    assert_ne!(generic_udos[0].id, bsb_udos[0].id);
    for csd in [document.to_csd().unwrap(), document.to_disk_csd().unwrap()] {
        assert!(csd.contains("opcode ToneGain,a,a"), "{csd}");
        assert!(csd.contains("opcode uniqueUDO0,a,a"), "{csd}");
        assert!(csd.contains("opcode uniqueUDO1(aSignal):a"), "{csd}");
        assert!(csd.contains("aWet uniqueUDO0 aDry"), "{csd}");
        assert!(csd.contains("aWet uniqueUDO1 aDry"), "{csd}");
        let notes: Vec<_> = csd
            .lines()
            .filter_map(|line| {
                let mut fields = line.split_whitespace();
                let voice = fields.next()?;
                matches!(voice, "i1" | "i2").then(|| {
                    (
                        voice,
                        fields.next().unwrap().parse::<f64>().unwrap(),
                        fields.next().unwrap().parse::<f64>().unwrap(),
                    )
                })
            })
            .collect();
        assert_eq!(notes, [("i1", 0.0, 0.2), ("i2", 0.4, 0.2)]);
    }
    let code = bsb_udos[0].code.replace("* 3", "* 2");
    let op = local(&bsb, text(&bsb_udos[0].id, &code));
    assert_eq!(op.label(), "Edit Instrument UDO");
    let applied = apply(&mut document, op);
    assert_eq!(
        applied.kind,
        ChangeKind::Arrangement(ArrangementChange {
            target: bsb.clone(),
            action: ArrangementActionKind::Opcode
        })
    );
    assert_eq!(applied.inverse.live_edit(), None);
    let edited = definitions(&document, &bsb);
    assert_eq!(edited[0].id, bsb_udos[0].id);
    assert_eq!(edited[0].code, code);
    assert_eq!(document.bsb_interface(&bsb).unwrap(), bsb_interface);
    assert_eq!(definitions(&document, &generic), generic_udos);
    assert_eq!(document.project_opcode_state().unwrap().opcodes, global);
    let csd = document.to_disk_csd().unwrap();
    assert!(csd.contains("opcode uniqueUDO1(aSignal):a\n    aOut = aSignal * 2"));
    let authored = save(&document);
    for row in global.iter().chain(&generic_udos).chain(&edited) {
        assert!(!authored.contains(&row.id));
    }
    let redo = document.replay(&applied.inverse).unwrap();
    assert_eq!(original, save(&document));
    assert_eq!(document.history_state(), original_state);
    document.replay(&redo.inverse).unwrap();
    assert_eq!(definitions(&document, &bsb), edited);
    let reloaded = load(&authored);
    assert_eq!(reloaded.to_disk_csd().unwrap(), csd);
    assert_ne!(
        definitions(&reloaded, &owner(&reloaded, "2"))[0].id,
        edited[0].id
    );
    assert_eq!(save(&reloaded), authored);
}

#[test]
fn copies_rekey_and_renumber_remove_and_replay_preserve_independent_identities() {
    let mut document = load(XML);
    let source = owner(&document, "1");
    let sibling = owner(&document, "2");
    let original_row = definitions(&document, &source).remove(0);
    let clipboard = document.copy_instrument(&source).unwrap();
    let pasted = apply(
        &mut document,
        ArrangementEdit::Paste {
            insert_after: None,
            clipboard,
        },
    );
    let ChangeKind::Arrangement(ArrangementChange { target: copy, .. }) = &pasted.kind else {
        panic!("expected arrangement change")
    };
    let copy_row = definitions(&document, copy).remove(0);
    assert_eq!(copy_row.name, original_row.name);
    assert_ne!(copy_row.id, original_row.id);
    let stale = command(
        &document,
        local(copy, text(&copy_row.id, "aSignal xin\nxout aSignal")),
    );
    let renumber = apply(
        &mut document,
        ArrangementEdit::Renumber {
            target: source.clone(),
            id: "8".into(),
        },
    );
    assert_eq!(owner(&document, "8"), source);
    assert_eq!(definitions(&document, &source)[0].id, original_row.id);
    assert_eq!(definitions(&document, copy)[0].id, copy_row.id);
    rejects(&mut document, stale, EditError::StaleRevision);
    let sibling_id = definitions(&document, &sibling)[0].id.clone();
    let project_id = document.project_opcode_state().unwrap().opcodes[0]
        .id
        .clone();
    let other_owner = command(&document, local(copy, text(&sibling_id, "xout 1")));
    rejects(
        &mut document,
        other_owner,
        EditError::MissingInstrumentOpcodeTarget,
    );
    let project_target = command(&document, local(copy, text(&project_id, "xout 1")));
    rejects(
        &mut document,
        project_target,
        EditError::InvalidInstrumentOpcodeTarget,
    );

    let copy_edit = apply(
        &mut document,
        local(
            copy,
            text(
                &copy_row.id,
                "aSignal xin\naOut = aSignal * 0.75\nxout aOut",
            ),
        ),
    );
    assert_eq!(definitions(&document, &source), vec![original_row.clone()]);
    let csd = document.to_disk_csd().unwrap();
    assert!(csd.contains("aOut = aSignal * 0.75"));
    let removal = apply(
        &mut document,
        ArrangementEdit::Remove {
            target: copy.clone(),
        },
    );
    assert_eq!(
        document.instrument_opcode_state(copy).unwrap_err(),
        EditError::MissingAssignmentTarget
    );
    let redo_removal = document.replay(&removal.inverse).unwrap();
    assert_eq!(definitions(&document, copy)[0].id, copy_row.id);
    let redo_edit = document.replay(&copy_edit.inverse).unwrap();
    assert_eq!(definitions(&document, copy), vec![copy_row.clone()]);
    let redo_renumber = document.replay(&renumber.inverse).unwrap();
    assert_eq!(owner(&document, "1"), source);
    let redo_paste = document.replay(&pasted.inverse).unwrap();
    assert_eq!(
        document.instrument_opcode_state(copy).unwrap_err(),
        EditError::MissingAssignmentTarget
    );
    document.replay(&redo_paste.inverse).unwrap();
    document.replay(&redo_renumber.inverse).unwrap();
    document.replay(&redo_edit.inverse).unwrap();
    assert_eq!(definitions(&document, copy)[0].id, copy_row.id);
    document.replay(&redo_removal.inverse).unwrap();
    assert_eq!(
        document.instrument_opcode_state(copy).unwrap_err(),
        EditError::MissingAssignmentTarget
    );
}

#[test]
fn local_list_commands_reuse_validation_and_replay() {
    let mut document = load(XML);
    let bsb = owner(&document, "2");
    let original = definitions(&document, &bsb).remove(0);
    let converted = apply(
        &mut document,
        local(
            &bsb,
            ProjectOpcodeEdit::Convert {
                id: original.id.clone(),
                style: ProjectOpcodeStyle::Classic,
            },
        ),
    );
    assert_eq!(definitions(&document, &bsb)[0].id, original.id);
    assert_eq!(definitions(&document, &bsb)[0].style, "CLASSIC");
    let copied = apply(
        &mut document,
        local(
            &bsb,
            ProjectOpcodeEdit::Duplicate {
                id: original.id.clone(),
            },
        ),
    );
    let copy = definitions(&document, &bsb).remove(1);
    assert_eq!(copy.name, "ToneGainCopy");
    let added = apply(
        &mut document,
        local(
            &bsb,
            ProjectOpcodeEdit::Add {
                style: ProjectOpcodeStyle::Modern,
                after: Some(original.id.clone()),
            },
        ),
    );
    let new = definitions(&document, &bsb).remove(1);
    assert_eq!(new.name, "newOpcode");
    let moved = apply(
        &mut document,
        local(
            &bsb,
            ProjectOpcodeEdit::Move {
                id: copy.id.clone(),
                to: 0,
            },
        ),
    );
    assert_eq!(definitions(&document, &bsb)[0].id, copy.id);
    let removed = apply(
        &mut document,
        local(&bsb, ProjectOpcodeEdit::Remove { id: new.id.clone() }),
    );
    assert_eq!(definitions(&document, &bsb).len(), 2);
    document.replay(&removed.inverse).unwrap();
    assert_eq!(definitions(&document, &bsb)[2], new);
    document.replay(&moved.inverse).unwrap();
    assert_eq!(definitions(&document, &bsb)[2], copy);
    document.replay(&added.inverse).unwrap();
    document.replay(&copied.inverse).unwrap();
    document.replay(&converted.inverse).unwrap();
    assert_eq!(definitions(&document, &bsb), vec![original]);
}

#[test]
fn scope_guards_expanded_bsb_and_unshadowed_external_callers() {
    let xml = XML
        .replacen("aWet ToneGain aDry\naOut", "aWet &lt;callName&gt; aDry\naOut", 1)
        .replace("<bsbObject type=\"blue.orchestra.blueSynthBuilder.BSBGroup\">",
            "<bsbObject type=\"blue.orchestra.blueSynthBuilder.BSBGroup\"><bsbObject type=\"blue.orchestra.blueSynthBuilder.BSBTextField\"><objectName>callName</objectName><value>ToneGain</value><textFieldWidth>100</textFieldWidth></bsbObject>");
    let mut document = load(&xml);
    let target = owner(&document, "2");
    let id = definitions(&document, &target)[0].id.clone();
    assert!(
        document
            .to_disk_csd()
            .unwrap()
            .contains("aWet uniqueUDO1 aDry")
    );
    let e = command(&document, local(&target, ProjectOpcodeEdit::Remove { id }));
    rejects(&mut document, e, EditError::ProjectOpcodeReferenced);

    let xml = XML.replace("aWet ToneGain aDry\nouts", "aWet poscil 0.02, 440\nouts");
    let mut uncalled = load(&xml);
    let target = owner(&uncalled, "1");
    let id = definitions(&uncalled, &target)[0].id.clone();
    apply(
        &mut uncalled,
        local(&target, ProjectOpcodeEdit::Remove { id }),
    );
    assert!(definitions(&uncalled, &target).is_empty());
    assert!(
        uncalled
            .to_disk_csd()
            .unwrap()
            .contains("aWet uniqueUDO0 aDry")
    );

    let xml = unshadowed_fixture();
    let mut external = load(&xml);
    let target = owner(&external, "1");
    let id = definitions(&external, &target)[0].id.clone();
    let e = command(&external, local(&target, ProjectOpcodeEdit::Remove { id }));
    rejects(&mut external, e, EditError::ProjectOpcodeReferenced);
}

fn unshadowed_fixture() -> String {
    XML.replacen("ToneGain</opcodeName>", "GlobalTone</opcodeName>", 1)
        .replace("aWet ToneGain aDry\nouts", "aWet poscil 0.02, 440\nouts")
        .replace(
            "<style>MODERN</style><opcodeName>ToneGain",
            "<style>MODERN</style><opcodeName>OwnTone",
        )
}

#[test]
fn unsupported_and_malformed_wire_owners_reject() {
    let mut document = load(XML);
    apply(&mut document, ArrangementEdit::AddBlueX7 {});
    let target = owner(&document, "3");
    assert_eq!(
        document.instrument_opcode_state(&target).unwrap_err(),
        EditError::UnsupportedInstrumentOpcodeOwner
    );
    let command = command(
        &document,
        local(
            &target,
            ProjectOpcodeEdit::Add {
                style: ProjectOpcodeStyle::default(),
                after: None,
            },
        ),
    );
    rejects(
        &mut document,
        command,
        EditError::UnsupportedInstrumentOpcodeOwner,
    );
    assert!(
        serde_json::from_str::<ArrangementEdit>(
            r#"{"type":"opcode","target":"x","edit":{"kind":"add"}}"#
        )
        .is_ok()
    );
    assert!(
        serde_json::from_str::<ArrangementEdit>(r#"{"type":"opcode","target":"x","edit":["add"]}"#)
            .is_err()
    );
}

fn with_generic_opcodes(xml: &str, local: &str) -> String {
    let (before, generic) = xml.split_once("<name>Generic Tone</name>").unwrap();
    let (body, tail) = generic.split_once("<opcodeList>").unwrap();
    let (_, after) = tail.split_once("</opcodeList>").unwrap();
    format!("{before}<name>Generic Tone</name>{body}<opcodeList>{local}</opcodeList>{after}")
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

#[test]
fn new_local_udo_never_redirects_an_existing_project_call() {
    let xml = with_generic_opcodes(
        &XML.replacen("ToneGain</opcodeName>", "newOpcode</opcodeName>", 1)
            .replacen("aWet ToneGain aDry", "aWet newOpcode aDry", 1),
        "",
    );
    let mut document = load(&xml);
    let target = owner(&document, "1");
    let original_csd = document.to_disk_csd().unwrap();
    assert!(original_csd.contains("aWet newOpcode aDry"));
    let original_xml = save(&document);
    let applied = apply(
        &mut document,
        local(
            &target,
            ProjectOpcodeEdit::Add {
                style: ProjectOpcodeStyle::Modern,
                after: None,
            },
        ),
    );
    let row = definitions(&document, &target).remove(0);
    assert_eq!(row.name, "newOpcode2");
    let edited_csd = document.to_disk_csd().unwrap();
    assert!(edited_csd.contains("aWet newOpcode aDry"));
    assert!(edited_csd.contains("opcode newOpcode2():void"));
    let redo = document.replay(&applied.inverse).unwrap();
    assert_eq!(document.to_disk_csd().unwrap(), original_csd);
    assert_eq!(save(&document), original_xml);
    document.replay(&redo.inverse).unwrap();
    assert_eq!(definitions(&document, &target), vec![row]);
    assert_eq!(document.to_disk_csd().unwrap(), edited_csd);
}

#[test]
fn duplicate_does_not_rebind_an_existing_call_via_equivalent_body_alias() {
    let xml = XML
        .replacen("ToneGain</opcodeName>", "FooCopy</opcodeName>", 1)
        .replacen("ToneGain</opcodeName>", "Foo</opcodeName>", 1)
        .replacen("aWet ToneGain aDry", "aWet FooCopy aDry", 1);
    let mut document = load(&xml);
    let target = owner(&document, "1");
    let original = definitions(&document, &target).remove(0);
    let original_csd = document.to_disk_csd().unwrap();
    assert!(original_csd.contains("aWet FooCopy aDry"));
    let applied = apply(
        &mut document,
        local(&target, ProjectOpcodeEdit::Duplicate { id: original.id }),
    );
    let copy = definitions(&document, &target).remove(1);
    assert_eq!(copy.name, "FooCopy2");
    assert_eq!(document.to_disk_csd().unwrap(), original_csd);
    let redo = document.replay(&applied.inverse).unwrap();
    assert_eq!(document.to_disk_csd().unwrap(), original_csd);
    document.replay(&redo.inverse).unwrap();
    assert_eq!(definitions(&document, &target)[1], copy);
    assert_eq!(document.to_disk_csd().unwrap(), original_csd);
}

#[test]
fn equivalence_cannot_remove_an_externally_called_local_name() {
    let mut document = load(&unshadowed_fixture());
    let target = owner(&document, "1");
    let original = definitions(&document, &target).remove(0);
    let global = document.project_opcode_state().unwrap().opcodes.remove(0);
    let code_change = command(&document, local(&target, text(&original.id, &global.code)));
    rejects(
        &mut document,
        code_change,
        EditError::ProjectOpcodeReferenced,
    );

    let xml = unshadowed_fixture()
        .replacen("<style>CLASSIC</style><opcodeName>GlobalTone</opcodeName><outTypes>a</outTypes><inTypes>a</inTypes>", "<style>MODERN</style><opcodeName>GlobalTone</opcodeName><outTypes>a</outTypes><inputArguments>aSignal</inputArguments>", 1)
        .replacen("aSignal xin\naOut = aSignal * 0.125", "aOut = aSignal * 0.5", 1);
    let mut document = load(&xml);
    let target = owner(&document, "1");
    let id = definitions(&document, &target)[0].id.clone();
    let conversion = command(
        &document,
        local(
            &target,
            ProjectOpcodeEdit::Convert {
                id,
                style: ProjectOpcodeStyle::Modern,
            },
        ),
    );
    rejects(
        &mut document,
        conversion,
        EditError::ProjectOpcodeReferenced,
    );
}

#[test]
fn body_deduplication_cannot_redirect_an_authored_local_call_twice() {
    let xml = XML.replacen("ToneGain</opcodeName>", "Foo</opcodeName>", 1)
        .replacen("Generic tone gain.</comments>\n          </udo>",r#"Generic tone gain.</comments>
          </udo>
          <udo><style>CLASSIC</style><opcodeName>Foo</opcodeName><outTypes>a</outTypes><inTypes>a</inTypes>
          <codeBody>aSignal xin
aOut = aSignal * 0.75
xout aOut</codeBody><comments>Another local gain</comments></udo>"#,1);
    let mut document = load(&xml);
    let target = owner(&document, "1");
    let local_rows = definitions(&document, &target);
    assert_eq!(local_rows.len(), 2);
    let global = document.project_opcode_state().unwrap().opcodes.remove(0);
    let before = document.to_disk_csd().unwrap();
    assert!(before.contains("aWet ToneGain aDry"));
    let edit = command(
        &document,
        local(&target, text(&local_rows[0].id, &global.code)),
    );
    rejects(&mut document, edit, EditError::ProjectOpcodeReferenced);
    assert_eq!(document.to_disk_csd().unwrap(), before);
}

#[test]
fn instrument_rename_cannot_compete_with_generated_aliases() {
    let mut document = load(XML);
    let target = owner(&document, "1");
    apply(
        &mut document,
        local(
            &target,
            ProjectOpcodeEdit::Add {
                style: ProjectOpcodeStyle::Modern,
                after: None,
            },
        ),
    );
    let id = definitions(&document, &target)[1].id.clone();
    let rename = command(&document, local(&target, rename(&id, "uniqueUDO0")));
    rejects(&mut document, rename, EditError::InvalidProjectOpcodeName);
}

const OVERLOADS: &str = "<udo><opcodeName>ToneGain</opcodeName><outTypes>a</outTypes><inTypes>a</inTypes><codeBody>aSignal xin\naOut = aSignal * 0.5\nxout aOut</codeBody></udo><udo><opcodeName>ToneGain</opcodeName><outTypes>a</outTypes><inTypes>ak</inTypes><codeBody>aSignal, kGain xin\naOut = aSignal * kGain\nxout aOut</codeBody></udo>";

#[test]
fn exported_overload_cannot_change_when_the_first_body_is_deduplicated() {
    let mut document = load(&with_generic_opcodes(&unshadowed_fixture(), OVERLOADS));
    let target = owner(&document, "1");
    let id = definitions(&document, &target)[0].id.clone();
    let code = document
        .project_opcode_state()
        .unwrap()
        .opcodes
        .remove(0)
        .code;
    let edit = command(&document, local(&target, text(&id, &code)));
    rejects(&mut document, edit, EditError::ProjectOpcodeReferenced);
}

#[test]
fn moving_a_called_embedded_overload_cannot_change_which_body_wins() {
    let mut document = load(&with_generic_opcodes(XML, OVERLOADS));
    let target = owner(&document, "1");
    let id = definitions(&document, &target)[1].id.clone();
    let reorder = command(
        &document,
        local(&target, ProjectOpcodeEdit::Move { id, to: 0 }),
    );
    rejects(&mut document, reorder, EditError::ProjectOpcodeReferenced);
}

#[test]
fn equivalent_body_cannot_give_an_exported_name_to_a_later_instrument() {
    let xml = unshadowed_fixture().replace("OwnTone</opcodeName>", "ToneGain</opcodeName>")
        .replace("</arrangement>", "<instrumentAssignment arrangementId=\"3\"><instrument type=\"blue.orchestra.GenericInstrument\"><name>Unshadowed Caller</name><instrumentText>aDry poscil 0.2, 440\naWet ToneGain aDry\nouts aWet, aWet</instrumentText></instrument></instrumentAssignment></arrangement>");
    let mut document = load(&xml);
    let target = owner(&document, "1");
    let id = definitions(&document, &target)[0].id.clone();
    let project_code = document
        .project_opcode_state()
        .unwrap()
        .opcodes
        .remove(0)
        .code;
    let edit = command(&document, local(&target, text(&id, &project_code)));
    rejects(&mut document, edit, EditError::ProjectOpcodeReferenced);
}

#[test]
fn grouped_edits_cannot_rebind_a_literal_generated_alias_within_one_owner() {
    use blue_data::project::ProjectOpcodeMoveDirection;
    let op = |name: &str, factor: usize| {
        format!(
            "<udo><style>CLASSIC</style><opcodeName>{name}</opcodeName><outTypes>k</outTypes>\
         <inTypes>k</inTypes><codeBody>kIn xin\nxout kIn * {factor}</codeBody></udo>"
        )
    };
    let xml = format!(
        r#"<blueData version="2.10.1">
        <opcodeList>{}{}</opcodeList>
        <arrangement>
          <instrumentAssignment arrangementId="1" isEnabled="true">
            <instrument type="blue.orchestra.GenericInstrument">
              <opcodeList>{}{}{}</opcodeList>
            </instrument>
          </instrumentAssignment>
          <instrumentAssignment arrangementId="2" isEnabled="true">
            <instrument type="blue.orchestra.GenericInstrument">
              <instrumentText>kValue uniqueUDO0 1</instrumentText>
            </instrument>
          </instrumentAssignment>
        </arrangement>
        <score><soundObject type="blue.soundObject.PolyObject"><soundLayer/></soundObject></score>
        </blueData>"#,
        op("FirstGain", 1),
        op("SecondGain", 2),
        op("FirstGain", 10),
        op("SecondGain", 20),
        op("LastGain", 30)
    );
    let mut document = load(&xml);
    let target = owner(&document, "1");
    let rows = definitions(&document, &target);
    assert!(
        document
            .to_disk_csd()
            .unwrap()
            .contains("opcode uniqueUDO0,k,k")
    );
    let moving = ProjectOpcodeEdit::MoveMany {
        ids: vec![rows[1].id.clone(), rows[2].id.clone()],
        direction: ProjectOpcodeMoveDirection::Up,
    };
    let removing = ProjectOpcodeEdit::RemoveMany {
        ids: vec![rows[0].id.clone(), rows[2].id.clone()],
    };
    for edit in [moving, removing] {
        let operation = command(&document, local(&target, edit));
        rejects(&mut document, operation, EditError::ProjectOpcodeReferenced);
    }
    // Authored calls are rewritten at compilation and need no literal alias guard.
    let mut independent = load(&xml.replace("kValue uniqueUDO0 1", "; kValue uniqueUDO0 1"));
    let target = owner(&independent, "1");
    let rows = definitions(&independent, &target);
    apply(
        &mut independent,
        local(
            &target,
            ProjectOpcodeEdit::MoveMany {
                ids: vec![rows[1].id.clone(), rows[2].id.clone()],
                direction: ProjectOpcodeMoveDirection::Up,
            },
        ),
    );
}
