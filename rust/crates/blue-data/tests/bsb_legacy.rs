use blue_data::project::{
    ProjectDocument, ResourceKind, ResourceOrigin, ResourceSource, read_resource_xml,
};

const INTERFACE: &str = r#"<graphicInterface>
  <uniqueNameManager defaultPrefix="bsbObj" nameIndex="-1"/>
  <bsbObject type="blue.orchestra.blueSynthBuilder.BSBGroup" uniqueId="root">
    <bsbObject type="blue.orchestra.blueSynthBuilder.BSBGroup">
      <bsbObject type="blue.orchestra.blueSynthBuilder.BSBTextField">
        <objectName>frequency</objectName><value>880</value>
      </bsbObject>
    </bsbObject>
    <bsbObject type="blue.orchestra.blueSynthBuilder.BSBLabel" uniqueId="bsb-0"/>
  </bsbObject>
</graphicInterface>"#;

fn project(interface: &str) -> String {
    include_str!("../../../fixtures/targets.blue")
        .replace(
            "blue.orchestra.GenericInstrument",
            "blue.orchestra.BlueSynthBuilder",
        )
        .replace("ifreq = p4", "ifreq = &lt;frequency&gt;")
        .replace("</instrument>", &format!("{interface}</instrument>"))
}

#[test]
fn nested_controls_reserve_later_ids_before_generating_missing_ones() {
    let mut doc = ProjectDocument::default();
    let report = doc.load_xml(&project(INTERFACE), "nested.blue", "first");
    assert!(report.ok, "{report:?}");
    assert_eq!(report.diagnostics.len(), 1);
    let issue = &report.diagnostics[0].issue;
    assert_eq!(issue.code, "R-BSB-UNIQUE-NAME-STATE");
    assert_eq!(issue.severity, "warning");
    assert_eq!(issue.member.as_deref(), Some("uniqueNameManager"));
    assert_eq!(issue.value.as_deref(), Some("-1"));
    assert!(
        issue
            .path
            .ends_with("/graphicInterface[1]/uniqueNameManager[1]")
    );
    let csd = doc.to_csd().unwrap();
    assert!(csd.contains("ifreq = 880"));
    let saved = doc.project().unwrap().save_xml();
    assert!(!saved.contains("uniqueNameManager"));
    for id in ["root", "bsb-0", "bsb-1", "bsb-2"] {
        assert_eq!(saved.matches(&format!("uniqueId=\"{id}\"")).count(), 1);
    }
    assert_eq!(doc.clone().project().unwrap().save_xml(), saved);
    let reload = doc.load_xml(&saved, "canonical.blue", "second");
    assert!(reload.ok && reload.diagnostics.is_empty(), "{reload:?}");
    assert_eq!(doc.project().unwrap().save_xml(), saved);
    assert_eq!(doc.to_csd().unwrap(), csd);
}

#[test]
fn direct_widgets_use_the_same_loader_at_all_resource_origins() {
    let graphic = r#"<graphicInterface><bsbObject type="blue.orchestra.blueSynthBuilder.BSBLabel"/></graphicInterface>"#;
    for (kind, input) in [
        (
            ResourceKind::Instrument,
            format!(r#"<instrument type="blue.orchestra.BlueSynthBuilder">{graphic}</instrument>"#),
        ),
        (ResourceKind::Effect, format!("<effect>{graphic}</effect>")),
    ] {
        for origin in [
            ResourceOrigin::Disk,
            ResourceOrigin::Library,
            ResourceOrigin::BlueShare,
        ] {
            let source = ResourceSource {
                kind,
                origin,
                label: "direct".into(),
                id_prefix: "legacy".into(),
            };
            let result = read_resource_xml(&input, &source);
            assert!(
                result.report.ok && result.report.diagnostics.is_empty(),
                "{:?}",
                result.report
            );
            let resource = result.value.unwrap();
            let saved = resource.save_xml();
            assert!(saved.contains("uniqueId=\"bsb-0\""));
            assert_eq!(saved, resource.clone().save_xml());
            assert_eq!(
                saved,
                read_resource_xml(&saved, &source).value.unwrap().save_xml()
            );
        }
    }
}

#[test]
fn invalid_widgets_and_unknown_naming_state_cannot_replace_a_project() {
    let mut doc = ProjectDocument::default();
    assert!(
        doc.load_xml(&project(INTERFACE), "original.blue", "original")
            .ok
    );
    let before = doc.project().unwrap().save_xml();
    for malformed in [
        INTERFACE.replace("bsb-0", ""),
        INTERFACE.replace("BSBTextField", "BSBUnknown"),
        INTERFACE.replace("bsbObj\"", "other\""),
        INTERFACE.replace("-1", "-2"),
        INTERFACE.replace("-1", "2147483648"),
        INTERFACE.replace("nameIndex=\"-1\"", ""),
        INTERFACE.replace("nameIndex=", "extra=\"0\" nameIndex="),
        INTERFACE.replace("-1\"/>", "-1\">payload</uniqueNameManager>"),
        INTERFACE.replace("-1\"/>", "-1\"><future/></uniqueNameManager>"),
    ] {
        let report = doc.load_xml(&project(&malformed), "bad.blue", "bad");
        assert!(!report.ok, "{malformed}");
        assert_eq!(doc.project().unwrap().save_xml(), before);
    }
}

#[test]
fn interface_root_is_reserved_only_for_generated_ids() {
    for (interface, id, count) in [
        (INTERFACE.replace("bsb-0", "root"), "root", 2),
        (INTERFACE.replace("root", "bsb-1"), "bsb-1", 1),
    ] {
        let mut doc = ProjectDocument::default();
        let report = doc.load_xml(&project(&interface), "legacy.blue", "study");
        assert!(report.ok, "{report:?}");
        assert_eq!(report.diagnostics.len(), 1);
        assert_eq!(report.diagnostics[0].issue.code, "R-BSB-UNIQUE-NAME-STATE");
        let saved = doc.project().unwrap().save_xml();
        assert_eq!(saved.matches(&format!(r#"uniqueId="{id}""#)).count(), count);
        let reload = doc.load_xml(&saved, "saved.blue", "study");
        assert!(reload.ok && reload.diagnostics.is_empty(), "{reload:?}");
        assert_eq!(doc.project().unwrap().save_xml(), saved);
    }
}
