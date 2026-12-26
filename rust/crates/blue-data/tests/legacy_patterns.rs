use blue_data::project::ProjectDocument;

#[test]
fn beta_pattern_layers_keep_order_and_require_an_unambiguous_destination() {
    let first =
        r#"<patternLayer name="A" solo="true"><patternData>0101</patternData></patternLayer>"#;
    let second = r#"<patternLayer name="B" muted="true"/>"#;
    let project = |version: &str, body: &str| {
        format!(
            r#"<blueData version="{version}"><score><patternsLayerGroup>{first}{body}{second}</patternsLayerGroup></score></blueData>"#
        )
    };
    let mut doc = ProjectDocument::default();
    for version in ["2.2.9", "2.3.0_beta1", "2.3.0_dev"] {
        for container in ["", "<patternLayers/>"] {
            let report = doc.load_xml(&project(version, container), "legacy", "test");
            assert!(report.ok, "{report:?}");
            let saved = doc.project().unwrap().save_xml();
            assert_eq!(saved.matches("<patternLayers>").count(), 1);
            assert!(saved.find("name=\"A\"").unwrap() < saved.find("name=\"B\"").unwrap());
            assert!(saved.contains("<patternData>0101"));
            assert!(doc.load_xml(&saved, "saved", "again").ok);
            assert_eq!(doc.project().unwrap().save_xml(), saved);
        }
    }
    let before = doc.project().unwrap().save_xml();
    for (version, body) in [
        ("2.3.0", ""),
        ("2.3.1_beta1", ""),
        ("2.2.0", "<patternLayers/><patternLayers/>"),
        ("2.2.0", "<patternLayers><patternLayer/></patternLayers>"),
        ("2.2.0", "<patternLayers extra='x'/>"),
        ("2.2.0", "<patternLayers>content</patternLayers>"),
        ("2.2.0", "<patternLayer><unknown/></patternLayer>"),
    ] {
        let report = doc.load_xml(&project(version, body), "bad", "test");
        assert!(!report.ok, "{version} {body}");
        assert!(
            report
                .diagnostics
                .last()
                .unwrap()
                .issue
                .path
                .contains("/patternsLayerGroup[1]")
        );
        assert_eq!(doc.project().unwrap().save_xml(), before);
    }
}
