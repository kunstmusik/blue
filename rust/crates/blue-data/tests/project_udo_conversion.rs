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

fn row(document: &ProjectDocument, slot: usize) -> ProjectOpcodeSnapshot {
    document
        .project_opcode_state()
        .unwrap()
        .opcodes
        .remove(slot)
}

fn convert(
    document: &mut ProjectDocument,
    slot: usize,
    style: ProjectOpcodeStyle,
) -> Result<Option<ProjectChange>, EditError> {
    let state = document.project_opcode_state().unwrap();
    let patch = ProjectOpcodeDefinitionPatch {
        document: state.document,
        revision: state.revision,
        edit: ProjectOpcodeEdit::Convert {
            id: state.opcodes[slot].id.clone(),
            style,
        },
    };
    assert_eq!(patch.label(), "Convert Project UDO Style");
    document.submit(ProjectOperation::ProjectOpcodeDefinition(patch))
}

#[test]
fn classic_to_modern_keeps_the_call_signature_and_replays_the_exact_original() {
    let mut document = loaded(XML);
    let old = row(&document, 0);
    let other = row(&document, 1);
    let xml = document.project().unwrap().save_xml();
    let original_csd = document.to_csd().unwrap();
    let savepoint = document.history_state();
    let edit = convert(&mut document, 0, ProjectOpcodeStyle::Modern)
        .unwrap()
        .unwrap();
    assert_eq!(edit.kind, ChangeKind::ProjectOpcode);
    assert_eq!(edit.inverse.live_edit(), None);
    let new = row(&document, 0);
    assert_eq!(new.id, old.id);
    assert_eq!(new.name, old.name);
    assert_eq!(new.comments, old.comments);
    assert_eq!(row(&document, 1), other);
    assert_eq!(new.style, "MODERN");
    assert_eq!(new.inputs, "aSignal, kGain");
    assert_eq!(new.out_types, "a");
    assert_eq!(new.code, "aScaled = aSignal * kGain\nxout aScaled");
    assert_eq!(
        new.source(),
        "opcode AdjustLevel(aSignal, kGain):a\n    aScaled = aSignal * kGain\n    xout aScaled\nendop"
    );
    let new_xml = document.project().unwrap().save_xml();
    let new_csd = document.to_csd().unwrap();
    assert_eq!(
        new_csd,
        original_csd.replace(old.source().trim_start(), &new.source())
    );
    assert_ne!(document.history_state(), savepoint);

    let redo = document.replay(&edit.inverse).unwrap();
    assert_eq!(document.history_state(), savepoint);
    assert_eq!(row(&document, 0), old);
    assert_eq!(document.project().unwrap().save_xml(), xml);
    assert_eq!(document.to_csd().unwrap(), original_csd);
    document.replay(&redo.inverse).unwrap();
    assert_eq!(row(&document, 0), new);
    assert_eq!(document.revision(), 3);
    assert_eq!(loaded(&new_xml).to_csd().unwrap(), new_csd);
}

#[test]
fn modern_to_classic_adds_one_binding_and_preserves_other_source() {
    let xml = XML
        .replace("kLevel, kOffset</inputArguments>", "kLevel, kOffset:k</inputArguments>")
        .replace(
            "kAdjusted = kLevel + kOffset",
            "\n\n; xin in a comment\nprints \"xin\"\n/*\nkLevel xin\n*/\nkAdjusted = kLevel + kOffset",
        );
    let mut document = loaded(&xml);
    let old = row(&document, 1);
    convert(&mut document, 1, ProjectOpcodeStyle::Classic)
        .unwrap()
        .unwrap();
    let classic = row(&document, 1);
    assert_eq!(classic.id, old.id);
    assert_eq!(classic.comments, old.comments);
    assert_eq!(classic.inputs, "kk");
    assert_eq!(classic.out_types, "k");
    assert_eq!(
        classic.code,
        format!(
            "kLevel, kOffset\txin\n{}",
            old.code.trim_start_matches('\n')
        )
    );

    convert(&mut document, 1, ProjectOpcodeStyle::Modern)
        .unwrap()
        .unwrap();
    let modern = row(&document, 1);
    assert_eq!(modern.inputs, "kLevel, kOffset");
    assert_eq!(modern.code, old.code.trim_start_matches('\n'));
    assert_eq!(modern.comments, old.comments);
}

#[test]
fn optional_rates_and_empty_signatures_convert_without_changing_arity() {
    let xml = XML.replace("<inTypes>ak</inTypes>", "<inTypes>aO</inTypes>");
    let mut document = loaded(&xml);
    convert(&mut document, 0, ProjectOpcodeStyle::Modern)
        .unwrap()
        .unwrap();
    assert_eq!(row(&document, 0).inputs, "aSignal, kGain:O");
    convert(&mut document, 0, ProjectOpcodeStyle::Classic)
        .unwrap()
        .unwrap();
    assert_eq!(row(&document, 0).inputs, "aO");

    let xml = XML
        .replace(
            "<inputArguments>kLevel, kOffset</inputArguments>",
            "<inputArguments/>",
        )
        .replace("<outTypes>k</outTypes>", "<outTypes>void</outTypes>")
        .replace(
            "kAdjusted = kLevel + kOffset\nxout kAdjusted",
            "prints \"hello\"",
        );
    let mut empty = loaded(&xml);
    convert(&mut empty, 1, ProjectOpcodeStyle::Classic)
        .unwrap()
        .unwrap();
    let classic = row(&empty, 1);
    assert_eq!(
        classic.source(),
        "\topcode AdjustLevel,0,0\n\nprints \"hello\"\n\n\tendop"
    );
    convert(&mut empty, 1, ProjectOpcodeStyle::Modern)
        .unwrap()
        .unwrap();
    let modern = row(&empty, 1);
    assert_eq!(
        modern.source(),
        "opcode AdjustLevel():void\n    prints \"hello\"\nendop"
    );
}

#[test]
fn ambiguous_bindings_defaults_types_and_writes_reject_atomically() {
    let cases = [
        (
            XML.replace("kGain xin", "kGain xin ; keep me"),
            0,
            ProjectOpcodeStyle::Modern,
            EditError::UnsupportedProjectOpcodeConversionXin,
        ),
        (
            XML.replace("kGain xin", "kGain xin\naSignal, kGain xin"),
            0,
            ProjectOpcodeStyle::Modern,
            EditError::UnsupportedProjectOpcodeConversionXin,
        ),
        (
            XML.replace("aSignal, kGain xin\n", ""),
            0,
            ProjectOpcodeStyle::Modern,
            EditError::UnsupportedProjectOpcodeConversionXin,
        ),
        (
            XML.replace("aSignal, kGain xin", "kGain xin"),
            0,
            ProjectOpcodeStyle::Modern,
            EditError::UnsupportedProjectOpcodeConversionXin,
        ),
        (
            XML.replace("aSignal, kGain xin", "print 1\naSignal, kGain xin"),
            0,
            ProjectOpcodeStyle::Modern,
            EditError::UnsupportedProjectOpcodeConversionXin,
        ),
        (
            XML.replace(
                "kLevel, kOffset</inputArguments>",
                "kLevel, kOffset = 0</inputArguments>",
            ),
            1,
            ProjectOpcodeStyle::Classic,
            EditError::UnsupportedProjectOpcodeConversionDefault,
        ),
        (
            XML.replace("<outTypes>a</outTypes>", "<outTypes>K</outTypes>"),
            0,
            ProjectOpcodeStyle::Modern,
            EditError::UnsupportedProjectOpcodeConversionSignature,
        ),
        (
            XML.replace(
                "kAdjusted = kLevel + kOffset",
                "kLevel += kOffset\nkAdjusted = kLevel",
            ),
            1,
            ProjectOpcodeStyle::Classic,
            EditError::UnsupportedProjectOpcodeConversionInputWrite,
        ),
        (
            XML.replace(
                "aScaled = aSignal * kGain",
                "aScaled, aSignal SomeOtherOpcode kGain",
            ),
            0,
            ProjectOpcodeStyle::Modern,
            EditError::UnsupportedProjectOpcodeConversionInputWrite,
        ),
    ];
    for (xml, slot, style, error) in cases {
        let mut document = loaded(&xml);
        let opposite = if slot == 0 {
            ProjectOpcodeStyle::Classic
        } else {
            ProjectOpcodeStyle::Modern
        };
        let previous = row(&document, slot);
        let source = document.project().unwrap().save_xml();
        let saved = document.history_state();
        assert!(convert(&mut document, slot, opposite).unwrap().is_none());
        assert_eq!(convert(&mut document, slot, style).unwrap_err(), error);
        assert_eq!(document.revision(), 0);
        assert_eq!(document.history_state(), saved);
        assert_eq!(document.project().unwrap().save_xml(), source);
        assert_eq!(row(&document, slot), previous);
    }
}

#[test]
fn preview_is_pure_and_preserves_draft_source() {
    let document = loaded(XML);
    let original = row(&document, 1);
    let draft = ProjectOpcodeSnapshot::format_source(
        "DraftName",
        ProjectOpcodeStyle::Modern,
        "(a, k[])",
        "iValue",
        "\n\taValue = iValue\nxout aValue, kArray\n\n",
    );
    assert_eq!(
        draft,
        "opcode DraftName(iValue):(a,k[])\n\n    \taValue = iValue\n    xout aValue, kArray\nendop"
    );
    assert_eq!(row(&document, 1), original);
    assert_eq!(document.revision(), 0);
    assert!(!original.source().contains(&original.comments));
}

#[test]
fn wire_conversion_requires_named_key_and_style() {
    let valid = r#"{"document":"doc","revision":1,"edit":{"kind":"convert","id":"target","style":"CLASSIC"}}"#;
    let patch = serde_json::from_str::<ProjectOpcodeDefinitionPatch>(valid).unwrap();
    assert_eq!(serde_json::to_string(&patch).unwrap(), valid);
    for invalid in [
        r#"{"document":"doc","revision":1,"edit":{"kind":"convert","style":"CLASSIC"}}"#,
        r#"{"document":"doc","revision":1,"edit":{"kind":"convert","id":"target"}}"#,
        r#"{"document":"doc","revision":1,"edit":{"kind":"convert","id":"target","style":null}}"#,
        r#"{"document":"doc","revision":1,"edit":{"kind":"convert","id":"target","style":"wrong"}}"#,
        r#"{"document":"doc","revision":1,"edit":{"kind":"convert","id":"target","style":"CLASSIC","code":"xout 0"}}"#,
    ] {
        assert!(serde_json::from_str::<ProjectOpcodeDefinitionPatch>(invalid).is_err());
    }
}

fn single_definition(modern: bool, inputs: &str, outputs: &str, code: &str) -> ProjectDocument {
    let (style, field) = if modern {
        ("MODERN", "inputArguments")
    } else {
        ("CLASSIC", "inTypes")
    };
    loaded(&format!(
        "<blueData version=\"2.10.1\"><opcodeList><udo><style>{style}</style><opcodeName>Test</opcodeName><{field}>{inputs}</{field}><outTypes>{outputs}</outTypes><codeBody>{code}</codeBody><comments>Retain</comments></udo></opcodeList><arrangement/><score><soundObject type=\"blue.soundObject.PolyObject\"><soundLayer name=\"Layer 1\"/></soundObject></score></blueData>"
    ))
}

fn assert_conversion_rejected(
    mut document: ProjectDocument,
    style: ProjectOpcodeStyle,
    expected: EditError,
) {
    let before = document.project().unwrap().save_xml();
    let saved = document.history_state();
    let row_before = row(&document, 0);
    assert_eq!(convert(&mut document, 0, style).unwrap_err(), expected);
    assert_eq!(document.revision(), 0);
    assert_eq!(document.history_state(), saved);
    assert_eq!(document.project().unwrap().save_xml(), before);
    assert_eq!(row(&document, 0), row_before);
}

#[test]
fn multiline_string_values_cannot_change_indentation_on_conversion() {
    for (modern, target) in [
        (false, ProjectOpcodeStyle::Modern),
        (true, ProjectOpcodeStyle::Classic),
    ] {
        for source in [
            "prints {{one\ntwo}}",
            "prints {{one {{two}}\nthree}}",
            "prints R{one\ntwo}R",
            "prints R{one R{two}R\nthree}R",
            "prints \"one\\\ntwo\"",
        ] {
            assert_conversion_rejected(
                single_definition(modern, "", "0", source),
                target,
                EditError::UnsupportedProjectOpcodeConversionMultilineString,
            );
        }
        let source = "; prints {{not a string\n/* prints R{not a string\n text }R */\nprints R{nested R{xin}R with xin}R";
        let mut allowed = single_definition(modern, "", "0", source);
        assert!(convert(&mut allowed, 0, target).unwrap().is_some());
        assert_eq!(row(&allowed, 0).code, source);
    }
}

#[test]
fn loop_counter_and_label_prefixed_input_writes_cannot_cross_calling_conventions() {
    for (modern, target) in [
        (false, ProjectOpcodeStyle::Modern),
        (true, ProjectOpcodeStyle::Classic),
    ] {
        for opcode in [
            "loop_lt", "loop_le", "loop_gt", "loop_ge", "looplt", "loople", "loopgt", "loopge",
        ] {
            for args in [
                " kCount, 1, 5, again",
                ",kCount,1,5,again",
                "(kCount, 1, 5, again)",
            ] {
                let source = format!("again:\n{opcode}{args}\nkOut = kCount * 2\nxout kOut");
                let source = if modern {
                    source
                } else {
                    format!("kCount xin\n{source}")
                };
                assert_conversion_rejected(
                    single_definition(modern, if modern { "kCount" } else { "k" }, "k", &source),
                    target,
                    EditError::UnsupportedProjectOpcodeConversionInputWrite,
                );
            }
        }
        for (input, classic_rate, statement) in [
            ("kCount", "k", "again: kCount += 1"),
            ("aSignal", "a", "noise: aSignal rand 1"),
        ] {
            let source = if modern {
                statement.to_owned()
            } else {
                format!("{input} xin\n{statement}")
            };
            assert_conversion_rejected(
                single_definition(
                    modern,
                    if modern { input } else { classic_rate },
                    "0",
                    &source,
                ),
                target,
                EditError::UnsupportedProjectOpcodeConversionInputWrite,
            );
        }
        let source = "; loop_lt kCount, 1, 5, again\nprints R{loop_lt kCount, 1, 5, again}R\nkOut = kCount * 2\nxout kOut";
        let source = if modern {
            source.to_owned()
        } else {
            format!("kCount xin\n{source}")
        };
        let mut allowed =
            single_definition(modern, if modern { "kCount" } else { "k" }, "k", &source);
        assert!(convert(&mut allowed, 0, target).unwrap().is_some());
    }
}

#[test]
fn classic_rejects_modern_only_xout_and_modern_rejects_classic_k_input() {
    for (inputs, outputs, code) in [
        ("", "a", "xout 0.25"),
        ("kValue", "a", "xout(kValue)"),
        ("", "a", "kValue:k init 2\nxout, kValue"),
        ("", "i", "kValue init 2\nxout kValue"),
        ("", "k", "aValue init 2\nxout aValue"),
        ("", "k", "kOne init 1\nkTwo init 2\nxout kOne\nxout kTwo"),
    ] {
        assert_conversion_rejected(
            single_definition(true, inputs, outputs, code),
            ProjectOpcodeStyle::Classic,
            EditError::UnsupportedProjectOpcodeConversionXout,
        );
    }
    for (outputs, code) in [
        ("k", "iValue init 2\nxout iValue"),
        ("a", "kNamed:a init 0\nxout kNamed"),
        ("a[]", "aValues[] init 2\nxout aValues"),
        ("k", "prints \"xout\"\n/* xout aOther */\nxout 0.25"),
    ] {
        let mut allowed = single_definition(true, "", outputs, code);
        assert!(
            convert(&mut allowed, 0, ProjectOpcodeStyle::Classic)
                .unwrap()
                .is_some()
        );
    }
    assert_conversion_rejected(
        single_definition(false, "K", "k", "kInput xin\nkOut = kInput * 2\nxout kOut"),
        ProjectOpcodeStyle::Modern,
        EditError::UnsupportedProjectOpcodeConversionSignature,
    );
}
