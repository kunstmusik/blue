use blue_data::project::{
    ArrangementEdit, ChangeKind, EditError, EffectEdit, MixerEdit, OpcodeDefinition, ProjectChange,
    ProjectDocument, ProjectOpcodeDefinitionPatch, ProjectOpcodeEdit, ProjectOpcodeStyle,
    ProjectOperation,
};

const PROJECT: &str = include_str!("../../../fixtures/project-udos.blue");
const INSTRUMENTS: &str = include_str!("../../../fixtures/instrument-udos.blue");
const MIXER: &str = include_str!("../../../fixtures/mixer-insert-study.blue");

fn load(xml: &str) -> ProjectDocument {
    let mut document = ProjectDocument::default();
    let report = document.load_xml(xml, "udo-transfer.blue", "udo-transfer");
    assert!(report.ok, "{report:?}");
    document
}

fn xml(document: &ProjectDocument) -> String {
    document.project().unwrap().checked_save_xml().unwrap()
}

fn definition(name: &str, modern: bool) -> OpcodeDefinition {
    OpcodeDefinition {
        name: name.into(),
        style: if modern {
            ProjectOpcodeStyle::Modern
        } else {
            ProjectOpcodeStyle::Classic
        },
        out_types: if modern { "k".into() } else { "a".into() },
        inputs: if modern { "kValue".into() } else { "a".into() },
        code: if modern {
            "xout kValue".into()
        } else {
            "aValue xin\nxout aValue".into()
        },
        comments: "Authored & retained.".into(),
    }
}

fn insert(after: Option<&str>, definitions: Vec<OpcodeDefinition>) -> ProjectOpcodeEdit {
    ProjectOpcodeEdit::Insert {
        after: after.map(str::to_owned),
        definitions,
    }
}

fn project_op(document: &ProjectDocument, edit: ProjectOpcodeEdit) -> ProjectOperation {
    let state = document.project_opcode_state().unwrap();
    ProjectOperation::ProjectOpcodeDefinition(ProjectOpcodeDefinitionPatch {
        document: state.document,
        revision: state.revision,
        edit,
    })
}

fn effect_op(
    document: &ProjectDocument,
    target: &str,
    commands: Vec<ProjectOpcodeEdit>,
) -> ProjectOperation {
    ProjectOperation::Mixer(
        document.mixer_patch(MixerEdit::EditEffect {
            target: target.into(),
            edits: commands
                .into_iter()
                .map(|edit| EffectEdit::Opcode { edit })
                .collect(),
        }),
    )
}

fn applied(document: &mut ProjectDocument, op: ProjectOperation) -> ProjectChange {
    document.submit(op).unwrap().unwrap()
}

fn rejects(document: &mut ProjectDocument, op: ProjectOperation, error: EditError) {
    let state = document.history_state();
    let revision = document.revision();
    let before = xml(document);
    let result = document.to_disk_csd().unwrap();
    assert_eq!(document.submit(op).unwrap_err(), error);
    assert_eq!(document.history_state(), state);
    assert_eq!(document.revision(), revision);
    assert_eq!(xml(document), before);
    assert_eq!(document.to_disk_csd().unwrap(), result);
}

#[test]
fn standalone_blue_exchange_preserves_authored_text_and_uses_canonical_void() {
    let mut source = definition("AssignGain", true);
    source.out_types.clear();
    source.inputs.clear();
    source.code = "\n\tprints \"A & B < C\"\r\n\n".into();
    source.comments = "\tKeep <these> notes & 🎵\r\n".into();
    let blue = source.to_xml();
    assert!(blue.contains("<outTypes>void</outTypes>"), "{blue}");
    assert_eq!(OpcodeDefinition::from_xml(&blue).unwrap(), source);
    assert_eq!(
        source.source(),
        "opcode AssignGain():void\n\n    \tprints \"A & B < C\"\nendop"
    );
    assert_eq!(
        OpcodeDefinition::from_xml(
            &blue
                .replace("<udo>", "<notUdo>")
                .replace("</udo>", "</notUdo>")
        )
        .unwrap_err(),
        EditError::InvalidOpcodeXml
    );
    assert_eq!(
        OpcodeDefinition::from_xml(&blue.replace("</udo>", "<unknown>data</unknown></udo>"))
            .unwrap_err(),
        EditError::InvalidOpcodeXml
    );
    for malformed in [" AssignGain", "AssignGain ", "Assign\nGain"] {
        let invalid = blue.replace(
            "<opcodeName>AssignGain</opcodeName>",
            &format!("<opcodeName>{malformed}</opcodeName>"),
        );
        assert_eq!(
            OpcodeDefinition::from_xml(&invalid).unwrap_err(),
            EditError::InvalidProjectOpcodeName,
        );
    }
    let classic = definition("AssignGain", false);
    assert_eq!(
        OpcodeDefinition::from_xml(&classic.to_xml()).unwrap(),
        classic
    );
    assert!(classic.source().starts_with("\topcode AssignGain,a,a"));
}

#[test]
fn multirow_project_insert_preserves_overloads_order_and_replay_identity() {
    let mut document = load(PROJECT);
    let original = document.project_opcode_state().unwrap().opcodes;
    let before = xml(&document);
    let saved = document.history_state();
    let sources = vec![
        definition("ExchangeGain", false),
        definition("ExchangeGain", true),
    ];
    let request = project_op(&document, insert(Some(&original[0].id), sources.clone()));
    let result = applied(&mut document, request);
    assert_eq!(result.kind, ChangeKind::ProjectOpcode);
    assert_eq!(document.revision(), 1);
    let rows = document.project_opcode_state().unwrap().opcodes;
    assert_eq!(rows[0], original[0]);
    assert_eq!(rows[3], original[1]);
    assert_ne!(rows[1].id, rows[2].id);
    assert_eq!(OpcodeDefinition::from(&rows[1]), sources[0]);
    assert_eq!(OpcodeDefinition::from(&rows[2]), sources[1]);
    let authored = xml(&document);
    let generated = document.to_disk_csd().unwrap();
    assert!(generated.contains("opcode ExchangeGain,a,a"), "{generated}");
    assert!(
        generated.contains("opcode ExchangeGain(kValue):k"),
        "{generated}"
    );
    for row in &rows {
        assert!(!authored.contains(&row.id));
    }
    let redo = document.replay(&result.inverse).unwrap();
    assert_eq!(document.history_state(), saved);
    assert_eq!(xml(&document), before);
    document.replay(&redo.inverse).unwrap();
    assert_eq!(document.project_opcode_state().unwrap().opcodes, rows);
    let reopened = load(&authored);
    assert_eq!(xml(&reopened), authored);
    assert_eq!(reopened.to_disk_csd().unwrap(), generated);
    assert_eq!(
        OpcodeDefinition::from(&reopened.project_opcode_state().unwrap().opcodes[2]),
        sources[1]
    );
}

#[test]
fn all_rows_validate_before_allocation_or_publication() {
    let mut document = load(PROJECT);
    let initial = document.project_opcode_state().unwrap();
    let valid = definition("Good", false);
    let mut invalid = definition("Bad", true);
    invalid.code = "xout 0\0".into();
    let stale = project_op(&document, insert(None, vec![valid.clone()]));
    let op = project_op(&document, insert(None, vec![valid.clone()]));
    let committed = applied(&mut document, op);
    let undo = document.replay(&committed.inverse).unwrap();
    for (edit, expected) in [
        (
            insert(None, vec![valid.clone(), invalid]),
            EditError::InvalidProjectText,
        ),
        (
            insert(None, vec![valid.clone(), valid]),
            EditError::DuplicateProjectOpcodeSignature,
        ),
        (insert(None, vec![]), EditError::EmptyOpcodeInsertion),
        (
            insert(Some("effect-opcode:wrong"), vec![definition("Valid", true)]),
            EditError::InvalidProjectOpcodeTarget,
        ),
    ] {
        let op = project_op(&document, edit);
        rejects(&mut document, op, expected);
        assert_eq!(
            document.project_opcode_state().unwrap().opcodes,
            initial.opcodes
        );
    }
    rejects(&mut document, stale, EditError::StaleRevision);
    document.replay(&undo.inverse).unwrap();
    assert_eq!(
        document.project_opcode_state().unwrap().opcodes[2].name,
        "Good"
    );
}

#[test]
fn local_clipboard_preserves_capture_safety_and_canonical_owner_scope() {
    let mut orchestra = load(INSTRUMENTS);
    let targets = orchestra.instrument_targets();
    let generic = &targets[0].id;
    let bsb = &targets[1].id;
    let snapshot = orchestra
        .instrument_opcode_state(generic)
        .unwrap()
        .opcodes
        .remove(0);
    let copied = OpcodeDefinition::from(&snapshot);
    let prepared = orchestra
        .opcode_paste_definition(Some(generic), &copied)
        .unwrap();
    assert_eq!(prepared.name, "ToneGainCopy");
    assert_eq!(prepared.code, copied.code);
    let cross_scope =
        ProjectOperation::Arrangement(orchestra.arrangement_patch(ArrangementEdit::Opcode {
            target: generic.clone(),
            edit: insert(
                Some(&orchestra.instrument_opcode_state(bsb).unwrap().opcodes[0].id),
                vec![prepared.clone()],
            ),
        }));
    rejects(
        &mut orchestra,
        cross_scope,
        EditError::MissingInstrumentOpcodeTarget,
    );
    let unsafe_import =
        ProjectOperation::Arrangement(orchestra.arrangement_patch(ArrangementEdit::Opcode {
            target: generic.clone(),
            edit: insert(None, vec![definition("ToneGain", true)]),
        }));
    rejects(
        &mut orchestra,
        unsafe_import,
        EditError::ProjectOpcodeReferenced,
    );
    let good =
        ProjectOperation::Arrangement(orchestra.arrangement_patch(ArrangementEdit::Opcode {
            target: generic.clone(),
            edit: insert(Some(&snapshot.id), vec![prepared]),
        }));
    applied(&mut orchestra, good);
    assert_eq!(
        orchestra
            .instrument_opcode_state(generic)
            .unwrap()
            .opcodes
            .len(),
        2
    );
    assert_eq!(
        orchestra
            .instrument_opcode_state(bsb)
            .unwrap()
            .opcodes
            .len(),
        1
    );
}

#[test]
fn effect_insert_aliases_address_each_row_and_survive_one_undo() {
    let mut document = load(MIXER);
    let master = document.mixer_snapshot().channels.pop().unwrap();
    let target = &master.pre[0].id;
    let other = &master.post[0].id;
    let initial = document.effect_opcode_state(target).unwrap().opcodes;
    let sibling = document.effect_opcode_state(other).unwrap().opcodes;
    let original = OpcodeDefinition::from(&initial[0]);
    let safe = document
        .opcode_paste_definition(Some(target), &original)
        .unwrap();
    assert_eq!(safe.name, "PreScaleCopy");
    let invalid = effect_op(
        &document,
        target,
        vec![insert(None, vec![definition("PreScale", false)])],
    );
    rejects(&mut document, invalid, EditError::DuplicateEffectOpcodeName);
    let edit_alias = |id: &str, name: &str| ProjectOpcodeEdit::Edit {
        id: id.into(),
        name: Some(name.into()),
        inputs: None,
        out_types: None,
        code: None,
        comments: None,
    };
    for alias in ["effect-opcode@0", "effect-opcode@0:2", "effect-opcode@0:01"] {
        let invalid = effect_op(
            &document,
            target,
            vec![
                insert(None, vec![safe.clone(), definition("Second", true)]),
                edit_alias(alias, "Edited"),
            ],
        );
        rejects(
            &mut document,
            invalid,
            EditError::InvalidEffectOpcodeBatchTarget,
        );
    }
    let op = effect_op(
        &document,
        target,
        vec![
            insert(None, vec![safe, definition("Second", true)]),
            edit_alias("effect-opcode@0:1", "EditedSecond"),
            ProjectOpcodeEdit::Move {
                id: "effect-opcode@0:0".into(),
                to: 2,
            },
        ],
    );
    let committed = applied(&mut document, op);
    assert_eq!(committed.kind, ChangeKind::Mixer);
    let edited = document.effect_opcode_state(target).unwrap().opcodes;
    assert_eq!(edited[1].name, "EditedSecond");
    assert_eq!(edited[2].name, "PreScaleCopy");
    assert_ne!(edited[2].id, initial[0].id);
    assert_eq!(
        document.effect_opcode_state(other).unwrap().opcodes,
        sibling
    );
    let undo = document.replay(&committed.inverse).unwrap();
    assert_eq!(
        document.effect_opcode_state(target).unwrap().opcodes,
        initial
    );
    document.replay(&undo.inverse).unwrap();
    assert_eq!(
        document.effect_opcode_state(target).unwrap().opcodes,
        edited
    );
}

#[test]
fn transfer_wire_accepts_only_named_valid_fields() {
    let good = definition("Good", false);
    let request = insert(None, vec![good.clone()]);
    let encoded = serde_json::to_value(&request).unwrap();
    assert_eq!(encoded["kind"], "insert");
    assert_eq!(encoded["definitions"][0]["outTypes"], "a");
    assert_eq!(
        serde_json::from_value::<ProjectOpcodeEdit>(encoded).unwrap(),
        request
    );
    for invalid in [
        r#"["Good","CLASSIC","a","a","xout a1",""]"#,
        r#"{"name":"Good","style":"CLASSIC","outTypes":"a","inputs":"a","code":"xout a1\u0000","comments":""}"#,
        r#"{"name":"Good","style":"CLASSIC","outTypes":"a","inputs":"a","code":"xout a1"}"#,
    ] {
        assert!(serde_json::from_str::<OpcodeDefinition>(invalid).is_err());
    }
}

#[test]
fn project_import_cannot_redirect_an_authored_alias_to_another_local_definition() {
    let x = "<udo><opcodeName>LocalX</opcodeName><outTypes>a</outTypes><inTypes>a</inTypes><codeBody>aValue xin\nxout aValue</codeBody></udo>";
    let y = "<udo><opcodeName>ImportY</opcodeName><outTypes>a</outTypes><inTypes>a</inTypes><codeBody>aValue xin\naOut = aValue * 2\nxout aOut</codeBody></udo>";
    let invoke = "aDry init 0\naWet LocalX aDry";
    let external = format!(
        "<arrangement><instrumentAssignment arrangementId=\"1\"><instrument type=\"blue.orchestra.GenericInstrument\"><opcodeList>{x}</opcodeList></instrument></instrumentAssignment><instrumentAssignment arrangementId=\"2\"><instrument type=\"blue.orchestra.GenericInstrument\"><instrumentText>{invoke}</instrumentText></instrument></instrumentAssignment></arrangement>"
    );
    let overlapping = format!(
        "<arrangement><instrumentAssignment arrangementId=\"1\"><instrument type=\"blue.orchestra.GenericInstrument\"><instrumentText>{invoke}</instrumentText><opcodeList>{x}{y}</opcodeList></instrument></instrumentAssignment></arrangement>"
    );
    for arrangement in [external, overlapping] {
        let mut document = load(&PROJECT.replace("<arrangement/>", &arrangement));
        let before = document.to_disk_csd().unwrap();
        assert!(before.contains("aWet LocalX aDry"));
        let op = project_op(&document, insert(None, vec![definition("ImportY", false)]));
        rejects(&mut document, op, EditError::ProjectOpcodeReferenced);
    }
}

#[test]
fn project_import_cannot_remove_an_opcode_called_by_another_effect() {
    let study = MIXER.replace(
        "; Master Post gain\naout1 = ain1 * &lt;gain&gt;\naout2 = ain2 * &lt;gain&gt;",
        "; Master Post gain\nkScale PreScale 1, &lt;gain&gt;\naout1 = ain1 * kScale\naout2 = ain2 * kScale",
    );
    let mut document = load(&study);
    let master = document.mixer_snapshot().channels.pop().unwrap();
    let row = document
        .effect_opcode_state(&master.pre[0].id)
        .unwrap()
        .opcodes
        .remove(0);
    let import = OpcodeDefinition {
        name: "AcquiredScale".into(),
        ..OpcodeDefinition::from(&row)
    };
    assert!(
        document
            .to_disk_csd()
            .unwrap()
            .contains("kScale PreScale 1,")
    );
    let op = project_op(&document, insert(None, vec![import]));
    rejects(&mut document, op, EditError::ProjectOpcodeReferenced);
}

#[test]
fn project_import_protects_local_defaults_that_do_not_follow_body_aliases() {
    let local = "<udo><opcodeName>LocalX</opcodeName><outTypes>k</outTypes><inTypes>k</inTypes><codeBody>kValue xin\nxout kValue</codeBody></udo>";
    let wrapper = "<udo><style>MODERN</style><opcodeName>Wrap</opcodeName><outTypes>k</outTypes><inputArguments>kVal = LocalX(1)</inputArguments><codeBody>xout kVal</codeBody></udo>";
    let fixture = PROJECT.replace(
        "<arrangement/>",
        &format!("<arrangement><instrumentAssignment arrangementId=\"1\"><instrument type=\"blue.orchestra.GenericInstrument\"><opcodeList>{local}{wrapper}</opcodeList></instrument></instrumentAssignment></arrangement>"),
    );
    let import = OpcodeDefinition {
        name: "ImportY".into(),
        style: ProjectOpcodeStyle::Classic,
        out_types: "k".into(),
        inputs: "k".into(),
        code: "kValue xin\nxout kValue".into(),
        comments: String::new(),
    };

    let mut defaults = load(&fixture);
    let before = defaults.to_disk_csd().unwrap();
    assert!(
        before.contains("opcode Wrap(kVal = LocalX(1)):k"),
        "{before}"
    );
    let op = project_op(&defaults, insert(None, vec![import.clone()]));
    rejects(&mut defaults, op, EditError::ProjectOpcodeReferenced);

    let mut body = load(&fixture.replace("kVal = LocalX(1)", "kVal").replace(
        "<codeBody>xout kVal</codeBody>",
        "<codeBody>kOut LocalX kVal\nxout kOut</codeBody>",
    ));
    let op = project_op(&body, insert(None, vec![import]));
    applied(&mut body, op);
    assert!(body.to_disk_csd().unwrap().contains("kOut ImportY kVal"));
}
