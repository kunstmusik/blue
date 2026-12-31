use blue_data::project::{
    ChangeKind, EditError, MachineEdit, ObjectPropertiesKind, OpcodeDefinition, ProjectDocument,
    ProjectOpcodeEdit, ProjectOperation, SoundObjectEdit,
};

const SINE: &str = include_str!("../../../fixtures/sine.blue");

fn definition(body: &str) -> String {
    format!(
        "<udo><style>CLASSIC</style><opcodeName>Gain</opcodeName><outTypes>a</outTypes>\
         <inTypes>a</inTypes><codeBody>aSignal xin\naOut = aSignal * {body}\nxout aOut</codeBody>\
         <comments/></udo>"
    )
}

fn machine(at: u8, unlocked: bool, body: &str) -> String {
    format!(
        r#"<soundObject type="Machine"><startTime>{at}</startTime><subjectiveDuration>1</subjectiveDuration>
        <outputMode>AUDIO</outputMode>
        <instrument type="blue.orchestra.BlueSynthBuilder" editEnabled="{unlocked}"><name>Same voice</name>
        <instrumentText>aDry poscil 0.2, 440
aWet Gain aDry
outs aWet, aWet</instrumentText><opcodeList>{}</opcodeList></instrument>
        <scoreGeneration mode="CSOUND_SCORE" languageType="PYTHON"><code/><noteText/><commandLine/></scoreGeneration>
        <comment/></soundObject>"#,
        definition(body)
    )
}

fn load(xml: &str) -> ProjectDocument {
    let mut document = ProjectDocument::default();
    let report = document.load_xml(xml, "machine-opcodes.blue", "machine-opcodes");
    assert!(report.ok, "{report:?}");
    document
}

fn fixture(unlocked: bool) -> ProjectDocument {
    let mut xml = SINE.replacen(
        "</soundLayer>",
        &format!(
            "{}{}</soundLayer>",
            machine(2, unlocked, "2"),
            machine(3, true, "3")
        ),
        1,
    );
    xml = xml.replacen(
        "</blueData>",
        &format!("<opcodeList>{}</opcodeList></blueData>", definition("1")),
        1,
    );
    load(&xml)
}

fn targets(document: &ProjectDocument) -> Vec<String> {
    document
        .object_properties_targets()
        .into_iter()
        .filter(|row| row.kind == ObjectPropertiesKind::Machine)
        .map(|row| row.id)
        .collect()
}

fn save(document: &ProjectDocument) -> String {
    document.project().unwrap().checked_save_xml().unwrap()
}

fn operation(
    document: &ProjectDocument,
    target: &str,
    edit: ProjectOpcodeEdit,
) -> ProjectOperation {
    ProjectOperation::SoundObject(document.sound_object_patch(
        target.to_owned(),
        SoundObjectEdit::Machine {
            edit: MachineEdit::Opcode { edit },
        },
    ))
}

fn edit_body(id: &str, code: &str) -> ProjectOpcodeEdit {
    ProjectOpcodeEdit::Edit {
        id: id.into(),
        name: None,
        inputs: None,
        out_types: None,
        code: Some(code.into()),
        comments: None,
    }
}

#[test]
fn machine_opcode_body_edits_isolate_same_names_and_replay() {
    let mut document = fixture(true);
    let placements = targets(&document);
    let [first, second] = placements.as_slice() else {
        panic!("two Machines")
    };
    let project = document.project_opcode_state().unwrap().opcodes;
    let local = document.machine_sound(first).unwrap().opcodes;
    let sibling = document.machine_sound(second).unwrap().opcodes;
    assert_eq!(
        [
            project[0].name.as_str(),
            local[0].name.as_str(),
            sibling[0].name.as_str()
        ],
        ["Gain"; 3]
    );
    assert_ne!(project[0].id, local[0].id);
    assert_ne!(sibling[0].id, local[0].id);
    let before = save(&document);
    let before_state = document.history_state();
    let before_csd = document.to_csd().unwrap();
    assert!(before_csd.contains("aWet uniqueUDO0 aDry"), "{before_csd}");
    assert!(before_csd.contains("aWet uniqueUDO1 aDry"), "{before_csd}");
    let edit = operation(
        &document,
        first,
        edit_body(&local[0].id, "aSignal xin\nxout aSignal * 4"),
    );
    let change = document.submit(edit).unwrap().unwrap();
    assert!(matches!(change.kind, ChangeKind::SoundObject));
    let committed = save(&document);
    assert_eq!(
        document.machine_sound(first).unwrap().opcodes[0].id,
        local[0].id
    );
    assert_eq!(document.machine_sound(second).unwrap().opcodes, sibling);
    assert_eq!(document.project_opcode_state().unwrap().opcodes, project);
    let csd = document.to_csd().unwrap();
    assert_ne!(csd, before_csd);
    assert!(csd.contains("xout aSignal * 4"), "{csd}");
    let redo = document.replay(&change.inverse).unwrap();
    assert_eq!(save(&document), before);
    assert_eq!(document.history_state(), before_state);
    assert_eq!(document.machine_sound(first).unwrap().opcodes, local);
    document.replay(&redo.inverse).unwrap();
    assert_eq!(save(&document), committed);
    assert_eq!(document.to_csd().unwrap(), csd);

    let reopened = load(&committed);
    assert_eq!(save(&reopened), committed);
    assert_eq!(reopened.to_csd().unwrap(), csd);
    let reopened_opcodes = reopened
        .machine_sound(&targets(&reopened)[0])
        .unwrap()
        .opcodes;
    assert_eq!(reopened_opcodes[0].code, "aSignal xin\nxout aSignal * 4");
    assert_ne!(reopened_opcodes[0].id, local[0].id);
}

#[test]
fn machine_opcode_rejects_locked_foreign_and_referenced_edits_atomically() {
    for unlocked in [true, false] {
        let mut document = fixture(unlocked);
        let placements = targets(&document);
        let [first, second] = placements.as_slice() else {
            panic!("two Machines")
        };
        let local = document.machine_sound(first).unwrap().opcodes;
        let sibling = document.machine_sound(second).unwrap().opcodes;
        let before = save(&document);
        let revision = document.revision();
        let error = if unlocked {
            EditError::ProjectOpcodeReferenced
        } else {
            EditError::MachineOpcodeLocked
        };
        let remove = operation(
            &document,
            first,
            ProjectOpcodeEdit::Remove {
                id: local[0].id.clone(),
            },
        );
        assert_eq!(document.submit(remove).unwrap_err(), error);
        if unlocked {
            let foreign = operation(&document, first, edit_body(&sibling[0].id, "xout 0"));
            assert_eq!(
                document.submit(foreign).unwrap_err(),
                EditError::MissingMachineOpcodeTarget
            );
            let project = document.project_opcode_state().unwrap().opcodes;
            let wrong_scope = operation(&document, first, edit_body(&project[0].id, "xout 0"));
            assert_eq!(
                document.submit(wrong_scope).unwrap_err(),
                EditError::InvalidMachineOpcodeTarget
            );
        }
        assert_eq!(save(&document), before);
        assert_eq!(document.revision(), revision);
    }
}

#[test]
fn machine_opcode_insertion_move_and_removal_keep_row_identity() {
    let mut document = fixture(true);
    let first = targets(&document).remove(0);
    let original = document.machine_sound(&first).unwrap().opcodes;
    let draft = OpcodeDefinition {
        name: "Shape".into(),
        ..OpcodeDefinition::from(&original[0])
    };
    let insert = operation(
        &document,
        &first,
        ProjectOpcodeEdit::Insert {
            after: None,
            definitions: vec![draft],
        },
    );
    let insert = document.submit(insert).unwrap().unwrap();
    let inserted = document.machine_sound(&first).unwrap().opcodes;
    assert_eq!(inserted[0].id, original[0].id);
    let id = inserted[1].id.clone();
    let move_first = operation(
        &document,
        &first,
        ProjectOpcodeEdit::Move {
            id: id.clone(),
            to: 0,
        },
    );
    let move_first = document.submit(move_first).unwrap().unwrap();
    assert_eq!(document.machine_sound(&first).unwrap().opcodes[0].id, id);
    let removal = operation(
        &document,
        &first,
        ProjectOpcodeEdit::Remove { id: id.clone() },
    );
    let removal = document.submit(removal).unwrap().unwrap();
    assert_eq!(document.machine_sound(&first).unwrap().opcodes, original);
    document.replay(&removal.inverse).unwrap();
    assert_eq!(document.machine_sound(&first).unwrap().opcodes[0].id, id);
    document.replay(&move_first.inverse).unwrap();
    assert_eq!(document.machine_sound(&first).unwrap().opcodes, inserted);
    document.replay(&insert.inverse).unwrap();
    assert_eq!(document.machine_sound(&first).unwrap().opcodes, original);
}

#[test]
fn machine_opcode_alias_edit_preserves_other_placements_callers() {
    let duplicate_source = definition("1").replacen("<opcodeName>Gain", "<opcodeName>Other", 1);
    let xml = SINE
        .replacen(
            "</soundLayer>",
            &format!("{}</soundLayer>", machine(2, true, "2")),
            1,
        )
        .replacen(
            "</blueData>",
            &format!("<opcodeList>{duplicate_source}</opcodeList></blueData>"),
            1,
        );
    let sibling = machine(3, true, "3").replace(&definition("3"), "");
    let mut document = load(&xml.replacen("</soundLayer>", &format!("{sibling}</soundLayer>"), 1));
    let csd = document.to_csd().unwrap();
    assert!(csd.contains("opcode Gain,a,a"), "{csd}");
    assert_eq!(csd.matches("aWet Gain aDry").count(), 2, "{csd}");
    let placements = targets(&document);
    let [first, _] = placements.as_slice() else {
        panic!("two Machines");
    };
    let local = document.machine_opcode_state(first).unwrap().opcodes;
    let body = "aSignal xin\naOut = aSignal * 1\nxout aOut";
    let patch = operation(&document, first, edit_body(&local[0].id, body));
    let (saved, revision, state) = (
        save(&document),
        document.revision(),
        document.history_state(),
    );
    assert!(matches!(
        document.submit(patch),
        Err(EditError::ProjectOpcodeReferenced)
    ));
    assert_eq!(
        (
            save(&document),
            document.revision(),
            document.history_state()
        ),
        (saved, revision, state)
    );
    assert_eq!(document.to_csd().unwrap(), csd);

    let mut only_local = load(&xml);
    let first = &targets(&only_local)[0];
    let local = only_local.machine_opcode_state(first).unwrap().opcodes;
    let patch = operation(&only_local, first, edit_body(&local[0].id, body));
    assert!(only_local.submit(patch).unwrap().is_some());
    let csd = only_local.to_csd().unwrap();
    assert!(csd.contains("aWet Other aDry"), "{csd}");
    assert!(!csd.contains("opcode Gain"), "{csd}");
}
#[test]
fn earlier_machine_cannot_capture_a_referenced_export_after_a_body_edit() {
    let earlier = machine(0, true, "1").replace("Gain", "Other");
    let local = machine(1, true, "2");
    let caller = machine(2, true, "3").replace(&definition("3"), "");
    let xml = SINE.replacen(
        "</soundLayer>",
        &format!("{earlier}{local}{caller}</soundLayer>"),
        1,
    );
    let mut document = load(&xml);
    let target = &targets(&document)[1];
    let key = &document.machine_opcode_state(target).unwrap().opcodes[0].id;
    let op = operation(
        &document,
        target,
        edit_body(key, "aSignal xin\naOut = aSignal * 1\nxout aOut"),
    );
    let before = save(&document);
    assert!(matches!(
        document.submit(op),
        Err(EditError::ProjectOpcodeReferenced)
    ));
    assert_eq!(save(&document), before);
}
#[test]
fn earlier_edit_cannot_retire_or_redirect_a_later_machines_callers() {
    let other = definition("1").replace("Gain", "Other");
    for (earlier, project_def, factor) in [
        (
            machine(0, true, "1").replace("Gain", "Other"),
            String::new(),
            2,
        ),
        (
            machine(0, true, "1"),
            format!("<opcodeList>{other}</opcodeList>"),
            3,
        ),
    ] {
        let later = machine(1, true, "2");
        let caller = machine(2, true, "3").replace(&definition("3"), "");
        let xml = SINE
            .replacen(
                "</soundLayer>",
                &format!("{earlier}{later}{caller}</soundLayer>"),
                1,
            )
            .replacen("</blueData>", &format!("{project_def}</blueData>"), 1);
        let mut document = load(&xml);
        let first = &targets(&document)[0];
        let key = &document.machine_opcode_state(first).unwrap().opcodes[0].id;
        let body = format!("aSignal xin\naOut = aSignal * {factor}\nxout aOut");
        let op = operation(&document, first, edit_body(key, &body));
        let before = (
            save(&document),
            document.revision(),
            document.to_csd().unwrap(),
        );
        assert!(matches!(
            document.submit(op),
            Err(EditError::ProjectOpcodeReferenced)
        ));
        assert_eq!(
            (
                save(&document),
                document.revision(),
                document.to_csd().unwrap()
            ),
            before
        );
    }
}
