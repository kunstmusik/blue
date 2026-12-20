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
