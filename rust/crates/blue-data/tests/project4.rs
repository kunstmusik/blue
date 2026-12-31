//! Project-only versus class-local migrations and their recovery boundaries.
use blue_data::project::{
    ProjectDocument, ResourceKind, ResourceOrigin, ResourceSource, read_resource_xml,
};

const SINE: &str = include_str!("../../../fixtures/sine.blue");

#[test]
fn full_scale_and_legacy_opcodes_are_migrated_once() {
    let old = SINE.replace("2.10.1", "2.1.9").replacen(
        "<score>",
        "<globalOrcSco><globalOrc>  ; keep\n0dbfs = 1 ; old\n  gkValue init 5\n</globalOrc></globalOrcSco>\
        <udo>opcode Gain, a, a\n asig xin\n xout asig\nendop</udo><score>",
        1,
    );
    let mut doc = ProjectDocument::default();
    let report = doc.load_xml(&old, "legacy.blue", "first");
    assert!(report.ok, "{report:?}");
    let saved = doc.project().unwrap().save_xml();
    assert!(saved.contains("  ; keep\n  gkValue init 5\n"));
    assert!(saved.contains("<opcodeName>Gain</opcodeName>"));
    let csd = doc.to_disk_csd().unwrap();
    assert_eq!(csd.matches("0dbfs").count(), 1);
    assert!(csd.contains("opcode Gain"));
    let reload = doc.load_xml(&saved, "saved.blue", "second");
    assert!(reload.ok && reload.diagnostics.is_empty());
    assert_eq!(doc.to_disk_csd().unwrap(), csd);
    for xml in [
        old.replace("0dbfs = 1", "0dbfs = 2"),
        old.replace("</udo>", "</udo><opcodeList/>"),
    ] {
        assert!(!doc.load_xml(&xml, "conflict.blue", "new").ok);
        assert_eq!(doc.project().unwrap().save_xml(), saved);
        assert!(doc.to_csd().is_err());
    }
    assert!(doc.load_xml(&saved, "recovered.blue", "new").ok);
    assert_eq!(doc.to_disk_csd().unwrap(), csd);
}

#[test]
fn standalone_opcodes_keep_source_and_reject_conflicting_signatures() {
    let xml = "<udo><opcodeName>Gain</opcodeName><outTypes>a</outTypes><inTypes>a</inTypes>\
               <codeBody>  asig xin\n  xout asig\n</codeBody></udo>";
    let bad = xml.replace("<inTypes>", "<inputArguments>x:a</inputArguments><inTypes>");
    for origin in [
        ResourceOrigin::Disk,
        ResourceOrigin::Library,
        ResourceOrigin::BlueShare,
    ] {
        let source = ResourceSource {
            kind: ResourceKind::Udo,
            origin,
            label: "Gain".to_owned(),
            id_prefix: "item".to_owned(),
        };
        let op = read_resource_xml(xml, &source).value.unwrap();
        assert!(op.save_xml().contains("  asig xin\n  xout asig\n"));
        let rejected = read_resource_xml(&bad, &source).snapshot();
        assert!(!rejected.report.ok);
        assert_eq!(
            rejected.report.diagnostics.last().unwrap().source.label,
            "Gain"
        );
        assert!(rejected.xml.is_none() && rejected.opcode_csd.is_none());
        let copy = read_resource_xml(&op.save_xml(), &source).value.unwrap();
        assert_eq!(copy.opcode_csd(), op.opcode_csd());
    }
}

#[test]
fn table_reservations_are_local_to_each_compilation() {
    let xml = SINE.replacen(
        "<score>",
        "<tables>f2 0 16 10 1\n ; f3</tables>\
        <globalOrcSco><globalOrc>giWave ftgen -1, 0, 16, 10, 1</globalOrc></globalOrcSco><score>",
        1,
    );
    let mut doc = ProjectDocument::default();
    assert!(doc.load_xml(&xml, "tables.blue", "tables").ok);
    let data = doc.project().unwrap();
    let mut numbers = data.table_numbers();
    numbers.reserve(4);
    assert_eq!(numbers.next(), Some(3));
    assert_eq!(numbers.next(), Some(5));
    assert_eq!(data.table_numbers().take(2).collect::<Vec<_>>(), [3, 4]);
    assert!(doc.to_csd().unwrap().contains("f2 0 16 10 1"));
    assert_eq!(data.clone().table_numbers().next(), Some(3));

    let signed = SINE.replacen(
        "<score>",
        "<tables>f-1 1 0\nf+2 0 16 10 1</tables><score>",
        1,
    );
    assert!(doc.load_xml(&signed, "signed.blue", "signed").ok);
    assert_eq!(
        doc.project()
            .unwrap()
            .table_numbers()
            .take(2)
            .collect::<Vec<_>>(),
        [1, 2]
    );
}

#[test]
fn historical_full_scale_only_transfers_active_assignments() {
    let mut doc = ProjectDocument::default();
    let fixture = |orc: &str| {
        format!(
            "<blueData version=\"2.1.9\"><projectProperties/><globalOrcSco><globalOrc>{orc}</globalOrc></globalOrcSco></blueData>"
        )
    };
    let comment = "/* résumé\n0dbfs = 2\n*/";
    let strings = "Sx = {{\n0dbfs=3\n}}\nSy = R{\n0dbfs=4\n}R\nSz = \"/*\"";
    let inactive = format!("{comment}\n{strings}\n; /*\n// /*");
    let mixed =
        format!("{inactive}\n 0dbfs = 0.5 ; active\n0dbfs=0.5 // repeated\ngkKeep init 3\n");
    let retained = format!("{inactive}\ngkKeep init 3\n");
    let open = "/* unclosed\n0dbfs = 2";
    for (before, after, enabled) in [
        ("/*\n0dbfs = 1\n*/", "/*\n0dbfs = 1\n*/", false),
        (comment, comment, false),
        (&inactive, &inactive, false),
        (open, open, false),
        ("/* header */ 0dbfs=1", "/* header */ 0dbfs=1", false),
        ("/* header\n*/ 0dbfs=1", "/* header\n*/ 0dbfs=1", false),
        ("0dbfs=0.5&#13;gkKeep init 3", "gkKeep init 3", true),
        ("0dbfs=0.5 ; old&#13;/* keep */", "/* keep */", true),
        (
            "; one&#13;&#10;0dbfs=0.5&#13;gkKeep init 3&#13;tail",
            "; one\r\ngkKeep init 3\rtail",
            true,
        ),
        (&mixed, &retained, true),
        (
            "0dbfs=0.5 /* keep\n0dbfs = 2\n*/\n",
            " /* keep\n0dbfs = 2\n*/\n",
            true,
        ),
    ] {
        let xml = fixture(before);
        let report = doc.load_xml(&xml, "old.blue", "legacy");
        assert!(report.ok, "{report:?}");
        let saved = doc.project().unwrap().save_xml();
        let parsed = roxmltree::Document::parse(&saved).unwrap();
        let field = |name: &str| {
            parsed
                .descendants()
                .find(|n| n.has_tag_name(name))
                .unwrap()
                .text()
                .unwrap()
        };
        assert_eq!(field("globalOrc"), after);
        for flag in ["useZeroDbFS", "diskUseZeroDbFS"] {
            assert_eq!(field(flag), enabled.to_string());
        }
        for value in ["zeroDbFS", "diskZeroDbFS"] {
            assert_eq!(field(value), if enabled { "0.5" } else { "1" });
        }
        assert!(doc.load_xml(&saved, "saved.blue", "fresh").ok);
        assert_eq!(doc.project().unwrap().save_xml(), saved);
    }
    let previous = doc.project().unwrap().save_xml();
    for ambiguous in [
        "#ifdef NEVER\n0dbfs=2\n#endif",
        "#define CHANGE #\n0dbfs=2\n#",
        "0dbfs = 1 /* crossing */ + 2",
        "0dbfs = 1\n0dbfs=2",
        "0dbfs = /* empty */",
    ] {
        let report = doc.load_xml(&fixture(ambiguous), "ambiguous.blue", "new");
        assert!(!report.ok);
        assert_eq!(report.diagnostics.last().unwrap().issue.code, "conflict");
        assert_eq!(doc.project().unwrap().save_xml(), previous);
    }
    let release = fixture(&mixed).replace("2.1.9", "2.1.10");
    assert!(doc.load_xml(&release, "release.blue", "again").ok);
    assert!(doc.project().unwrap().save_xml().contains(&mixed));
}
