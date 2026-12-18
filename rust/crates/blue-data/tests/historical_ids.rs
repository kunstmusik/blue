use blue_data::project::{
    ProjectDocument, ResourceKind, ResourceOrigin, ResourceSource, read_resource_xml,
};

const SINE: &str = include_str!("../../../../skills/blue-projects/assets/example.blue");

#[test]
fn missing_presets_reserve_later_ids_and_cannot_repair_selections() {
    let source = ResourceSource {
        kind: ResourceKind::Preset,
        origin: ResourceOrigin::Library,
        label: "presets".into(),
        id_prefix: "test".into(),
    };
    let xml = r#"<presetGroup currentPresetUniqueId="preset-1"><preset/><presetGroup><preset/><preset uniqueId="preset-1"/></presetGroup></presetGroup>"#;
    let result = read_resource_xml(xml, &source);
    assert!(result.report.ok, "{:?}", result.report);
    let saved = result.value.unwrap().clone().save_xml();
    let ids: Vec<_> = saved
        .split(" uniqueId=\"")
        .skip(1)
        .map(|text| text.split('"').next().unwrap())
        .collect();
    assert_eq!(ids, ["preset-2", "preset-3", "preset-1"]);
    assert!(saved.contains(r#"currentPresetUniqueId="preset-1""#));
    assert_eq!(
        read_resource_xml(&saved, &source).value.unwrap().save_xml(),
        saved
    );
    for bad in [
        xml.replacen("preset-1", "preset-2", 1),
        xml.replacen("<preset/>", r#"<preset uniqueId="preset-1"/>"#, 1),
        xml.replace("<preset/>", r#"<preset uniqueId=" "/>"#),
    ] {
        assert!(read_resource_xml(&bad, &source).value.is_none());
    }
}

#[test]
fn missing_live_ids_skip_authored_and_stale_set_ids() {
    let live = r#"<liveData><liveObject/><liveObject uniqueId="live-1"/><liveObject/><liveObjectSetList><liveObjectSet><liveObjectRef>live-2</liveObjectRef><liveObjectRef>live-1</liveObjectRef></liveObjectSet></liveObjectSetList></liveData>"#;
    let xml = SINE.replace("</blueData>", &format!("{live}</blueData>"));
    let mut doc = ProjectDocument::default();
    let report = doc.load_xml(&xml, "legacy", "test");
    assert!(report.ok, "{report:?}");
    assert_eq!(report.diagnostics[0].issue.code, "P-LIVE-UNRESOLVED-REF");
    let saved = doc.clone().project().unwrap().save_xml();
    let ids: Vec<_> = saved
        .split("<liveObject uniqueId=\"")
        .skip(1)
        .map(|text| text.split('"').next().unwrap())
        .collect();
    assert_eq!(ids, ["live-3", "live-1", "live-4"]);
    assert!(saved.contains("<liveObjectRef>live-2</liveObjectRef>"));
    let reloaded = doc.load_xml(&saved, "current", "other");
    assert!(reloaded.ok);
    assert_eq!(reloaded.diagnostics[0].issue.code, "P-LIVE-UNRESOLVED-REF");
    assert_eq!(doc.project().unwrap().save_xml(), saved);
    for bad in [xml.replace("<liveObject/>",r#"<liveObject uniqueId="live-1"/>"#),xml.replace("live-1"," "),xml.replace("<liveData>",r#"<liveData><liveObjectBins columns="1" rows="1"><bin><liveObject/></bin></liveObjectBins>"#)] {
        assert!(!doc.load_xml(&bad,"bad","test").ok);
        assert_eq!(doc.project().unwrap().save_xml(),saved);
    }
}
