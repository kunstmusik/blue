//! Relocate historical Score panning without changing Mixer defaults.
use blue_data::project::ProjectDocument;

fn save(doc: &ProjectDocument) -> String {
    doc.project().unwrap().checked_save_xml().unwrap()
}

fn verify_canonical(doc: &ProjectDocument) {
    let saved = save(doc);
    let score = saved
        .split_once("<score")
        .unwrap()
        .1
        .split_once('>')
        .unwrap()
        .0;
    for name in ["panningEnabled", "panLawDb", "panOffCenterBoost"] {
        assert!(!score.contains(name));
        assert_eq!(saved.matches(&format!("{name}=\"")).count(), 1);
    }
    let mut reopened = ProjectDocument::default();
    let report = reopened.load_xml(&saved, "saved.blue", "reopened");
    assert!(report.ok && report.diagnostics.is_empty(), "{report:?}");
    assert_eq!(save(&reopened), saved);
}

#[test]
fn synthesis_retains_the_disabled_mixer_and_meter_defaults() {
    for law in ["0", "-3", "-4.5", "-6"] {
        let mut doc = ProjectDocument::default();
        let xml = format!(
            r#"<blueData><score panningEnabled="True" panLawDb="{law}" panOffCenterBoost="true"/></blueData>"#
        );
        let report = doc.load_xml(&xml, "legacy.blue", "legacy");
        assert!(report.ok && report.diagnostics.is_empty(), "{report:?}");
        let mixer = doc.mixer_snapshot();
        assert!(!mixer.enabled && !mixer.meters_enabled);
        assert!(mixer.panning_enabled && mixer.pan_off_center_boost);
        assert_eq!(mixer.pan_law_db, law.parse::<f64>().unwrap());
        verify_canonical(&doc);
    }
}

#[test]
fn compare_typed_values_and_fill_only_missing_fields() {
    let mut doc = ProjectDocument::default();
    let xml = r#"<blueData><score panningEnabled=" TRUE " panLawDb="-45e-1" panOffCenterBoost="true"/>
        <mixer panningEnabled="true" panLawDb="-4.50"><enableMeters>true</enableMeters></mixer></blueData>"#;
    let report = doc.load_xml(xml, "mixed.blue", "mixed");
    assert!(report.ok && report.diagnostics.is_empty(), "{report:?}");
    let mixer = doc.mixer_snapshot();
    assert!(mixer.enabled && mixer.meters_enabled);
    assert!(mixer.panning_enabled && mixer.pan_off_center_boost);
    assert_eq!(mixer.pan_law_db, -4.5);
    verify_canonical(&doc);
}

#[test]
fn conflicts_warn_for_each_original_score_attribute_in_migration_order() {
    let mut doc = ProjectDocument::default();
    let xml = r#"<blueData><mixer panLawDb="-3" panningEnabled="false" panOffCenterBoost="true"/>
        <score panOffCenterBoost="false" panLawDb=" -6.0 " panningEnabled="TRUE"/></blueData>"#;
    let report = doc.load_xml(xml, "both.blue", "both");
    assert!(report.ok, "{report:?}");
    assert_eq!(report.diagnostics.len(), 3);
    for (diagnostic, (field, raw)) in report.diagnostics.iter().zip([
        ("panningEnabled", "TRUE"),
        ("panLawDb", " -6.0 "),
        ("panOffCenterBoost", "false"),
    ]) {
        let issue = &diagnostic.issue;
        assert_eq!(issue.severity, "warning");
        assert_eq!(issue.code, "P-PANNING-PRECEDENCE");
        assert_eq!(issue.path, format!("/blueData/score[1]/@{field}"));
        assert_eq!(issue.value.as_deref(), Some(raw));
    }
    let mixer = doc.mixer_snapshot();
    assert!(!mixer.panning_enabled && mixer.pan_off_center_boost);
    assert_eq!(mixer.pan_law_db, -3.0);
    verify_canonical(&doc);
}

#[test]
fn invalid_values_in_either_owner_preserve_the_previous_project() {
    let mut doc = ProjectDocument::default();
    assert!(
        doc.load_xml("<blueData><score/></blueData>", "before.blue", "before")
            .ok
    );
    let saved = save(&doc);
    let state = doc.history_state();
    for (field, valid, bad) in [
        ("panningEnabled", "true", "1"),
        ("panLawDb", "-3", "-5"),
        ("panLawDb", "0", "-3dB"),
        ("panOffCenterBoost", "false", ""),
    ] {
        for (score, mixer, owner) in [
            (bad, valid, "score"),
            (valid, bad, "mixer"),
            (bad, bad, "score"),
        ] {
            let xml = format!(
                r#"<blueData><mixer {field}="{mixer}"/><score {field}="{score}"/></blueData>"#
            );
            let report = doc.load_xml(&xml, "bad.blue", "bad");
            assert!(!report.ok, "{xml}");
            let issue = &report.diagnostics.last().unwrap().issue;
            assert_eq!(issue.code, "value");
            assert_eq!(issue.path, format!("/blueData/{owner}[1]/@{field}"));
            assert_eq!(issue.value.as_deref(), Some(bad));
            assert_eq!(doc.history_state(), state);
            assert_eq!(save(&doc), saved);
        }
    }
}
