use blue_data::project::{
    ChangeKind, EditError, ProjectCodeField, ProjectCodePatch, ProjectDocument, ProjectOperation,
};

const XML: &str = include_str!("../../../fixtures/targets.blue");

fn load(xml: &str) -> ProjectDocument {
    let mut document = ProjectDocument::default();
    let report = document.load_xml(xml, "project code.blue", "code");
    assert!(report.ok, "{report:?}");
    document
}

fn code(document: &ProjectDocument, field: ProjectCodeField, text: &str) -> ProjectOperation {
    ProjectOperation::ProjectCode(document.project_code_patch(field, text.into()))
}

fn save(document: &ProjectDocument) -> String {
    document.project().unwrap().checked_save_xml().unwrap()
}

#[test]
fn authored_fields_save_and_reopen_independently_in_csd_order() {
    use ProjectCodeField::{GlobalOrchestra, GlobalScore, Tables};
    let mut doc = load(&XML.replace(
        "</instrument>",
        "<globalOrc>giLocal init 2</globalOrc><globalSco>; local score</globalSco></instrument>",
    ).replace("</blueData>", "<renderStartTime>0.25</renderStartTime></blueData>"));
    let instrument = doc.instrument_targets()[0].clone();
    let base = save(&doc);
    let savepoint = doc.history_state();
    let sections = [
        (Tables, "f1 0 16 10 1\n\t; table <&>\r\n"),
        (GlobalOrchestra, "giProject init 1\n\t; orc <&>\r\n"),
        (GlobalScore, "; Start <RENDER_START>\r\n\t; sco <&>\n\n"),
    ];
    let mut changes = vec![];
    for (field, text) in sections {
        let change = doc.submit(code(&doc, field, text)).unwrap().unwrap();
        assert_eq!(change.kind, ChangeKind::ProjectCode(field));
        assert_eq!(change.inverse.live_edit(), None);
        assert_eq!(doc.project_code(field), Ok(text));
        changes.push((field, change));
    }
    assert_eq!(doc.revision(), 3);
    assert_ne!(doc.history_state(), savepoint);
    assert_eq!(doc.instrument_targets()[0], instrument);

    let authored = save(&doc);
    let reopened = load(&authored);
    assert_eq!(save(&reopened), authored);
    for (field, text) in sections {
        assert_eq!(reopened.project_code(field), Ok(text));
    }
    assert_eq!(doc.to_csd().unwrap(), reopened.to_csd().unwrap());
    assert_eq!(doc.to_disk_csd().unwrap(), reopened.to_disk_csd().unwrap());
    for csd in [doc.to_csd().unwrap(), doc.to_disk_csd().unwrap()] {
        let ordered_sections = [
            "<CsInstruments>",
            "giProject init 1",
            "giLocal init 2",
            "<CsScore>",
            "f1 0 16 10 1",
            "; Start 0.25",
            "; local score",
        ];
        let mut offset = 0;
        for section in ordered_sections {
            offset += csd[offset..]
                .find(section)
                .unwrap_or_else(|| panic!("Missing {section:?} in {csd}"));
        }
    }

    let mut next = vec![];
    for (field, change) in changes.into_iter().rev() {
        let redo = doc.replay(&change.inverse).unwrap();
        assert_eq!(redo.kind, ChangeKind::ProjectCode(field));
        assert_eq!(doc.project_code(field), Ok(""));
        assert_eq!(doc.instrument_targets()[0], instrument);
        next.push(redo);
    }
    assert_eq!(doc.revision(), 6);
    assert_eq!(doc.history_state(), savepoint);
    assert_eq!(save(&doc), base);
    for redo in next.into_iter().rev() {
        doc.replay(&redo.inverse).unwrap();
    }
    assert_eq!(doc.revision(), 9);
    assert_eq!(save(&doc), authored);
}

#[test]
fn rejection_and_no_op_preserve_revision_savepoint_and_redo() {
    use ProjectCodeField::{GlobalOrchestra, GlobalScore, Tables};
    let mut doc = load(XML);
    let savepoint = doc.history_state();
    let original = save(&doc);
    let stale = code(&doc, Tables, "f2 0 16 10 1");
    let other = load(XML);
    let foreign = code(&other, Tables, "f2 0 16 10 1");
    let committed = doc
        .submit(code(&doc, GlobalOrchestra, "giEdit init 1"))
        .unwrap()
        .unwrap();
    let redo = doc.replay(&committed.inverse).unwrap();
    let revision = doc.revision();
    let invalid = code(&doc, GlobalScore, "not allowed \0");
    for (operation, error) in [
        (stale, EditError::StaleRevision),
        (foreign, EditError::WrongDocument),
        (invalid, EditError::InvalidProjectText),
    ] {
        let ProjectOperation::ProjectCode(patch) = &operation else {
            unreachable!()
        };
        assert_eq!(doc.validate_project_code(patch), Err(error));
        assert_eq!(doc.submit(operation).unwrap_err(), error);
    }
    assert!(doc.submit(code(&doc, GlobalScore, "")).unwrap().is_none());
    assert_eq!(doc.revision(), revision);
    assert_eq!(doc.history_state(), savepoint);
    assert_eq!(save(&doc), original);
    assert_eq!(
        doc.replay(&redo.inverse).unwrap().kind,
        ChangeKind::ProjectCode(GlobalOrchestra)
    );
}

#[test]
fn table_allocators_follow_committed_code_and_history() {
    use ProjectCodeField::{GlobalOrchestra, GlobalScore, Tables};
    let line = r#"<soundObject type="blue.soundObject.LineObject">
        <startTime>0</startTime><subjectiveDuration>2</subjectiveDuration>
        <line min="0" max="1" name="gain" version="2"><linePoint x="0" y="0"/><linePoint x="1" y="1"/></line>
    </soundObject>"#;
    let mut doc = load(&XML.replacen("</soundLayer>", &format!("{line}</soundLayer>"), 1));
    assert!(doc.to_disk_csd().unwrap().contains("f1 0 16384 -7"));
    doc.submit(code(&doc, Tables, "f1 0 16 10 1"))
        .unwrap()
        .unwrap();
    doc.submit(code(&doc, GlobalOrchestra, "giWave ftgen -2, 0, 16, 10, 1"))
        .unwrap()
        .unwrap();
    let score = doc
        .submit(code(&doc, GlobalScore, "f3 0 16 10 1"))
        .unwrap()
        .unwrap();
    for csd in [doc.to_csd().unwrap(), doc.to_disk_csd().unwrap()] {
        assert!(csd.contains("f1 0 16 10 1\nf4 0 16384 -7"), "{csd}");
    }
    let next = || doc.project().unwrap().table_numbers().next();
    // The detached allocator includes Tables and global-orchestra ftgen.
    // Timeline compilation also reserves global score declarations.
    assert_eq!(next(), Some(3));
    assert_eq!(next(), Some(3));
    let redo = doc.replay(&score.inverse).unwrap();
    assert!(doc.to_disk_csd().unwrap().contains("f3 0 16384 -7"));
    doc.replay(&redo.inverse).unwrap();
    assert!(doc.to_disk_csd().unwrap().contains("f4 0 16384 -7"));
}

#[test]
fn wire_patch_uses_named_fields_and_exact_section_names() {
    use ProjectCodeField::{GlobalOrchestra, GlobalScore, Tables};
    let doc = load(XML);
    for (field, name, label) in [
        (Tables, "tables", "Edit Tables"),
        (GlobalOrchestra, "globalOrchestra", "Edit Global Orchestra"),
        (GlobalScore, "globalScore", "Edit Global Score"),
    ] {
        let patch = doc.project_code_patch(field, "text".into());
        let wire = serde_json::to_value(&patch).unwrap();
        assert_eq!(wire["field"], name);
        assert_eq!(field.label(), label);
        assert_eq!(
            serde_json::from_value::<ProjectCodePatch>(wire).unwrap(),
            patch
        );
    }
    for json in [
        r#"{"document":"document","revision":0,"field":{"tables":null},"text":"text"}"#,
        r#"["document",0,"tables","text"]"#,
        r#"{"document":"document","revision":0,"field":"instrument","text":"text"}"#,
        r#"{"document":"document","revision":0,"field":"tables","text":"text","extra":null}"#,
    ] {
        assert!(serde_json::from_str::<ProjectCodePatch>(json).is_err());
    }
}
