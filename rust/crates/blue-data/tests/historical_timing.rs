use blue_data::project::{
    ProjectDocument, ResourceKind, ResourceOrigin, ResourceSource, read_resource_xml,
};

const SINE: &str = include_str!("../../../../skills/blue-projects/assets/example.blue");
const TEMPO: &str = r#"<tempo><enabled>false</enabled><visible>true</visible><line min="60" max="180"><points>0,0.25 4,0.5</points></line></tempo>"#;

fn round_trip(input: &str) -> String {
    let mut doc = ProjectDocument::default();
    let report = doc.load_xml(input, "legacy", "test");
    assert!(report.ok, "{report:?}");
    let xml = doc.clone().project().unwrap().save_xml();
    assert!(doc.load_xml(&xml, "saved", "test").ok);
    assert_eq!(doc.project().unwrap().save_xml(), xml);
    xml
}

#[test]
fn root_group_moves_timing_to_score_and_keeps_disabled_linear_map() {
    let old = SINE.replace("2.10.1","2.2.0").replace("  <score>\n",TEMPO).replace("  </score>","")
    .replacen("<startTime ", "<pixelSecond>50</pixelSecond><snapValue>0.33</snapValue><timeUnit>5</timeUnit><startTime ",1);
    let xml = round_trip(&old);
    let timing = xml
        .split("<score")
        .nth(1)
        .unwrap()
        .split("<soundObject")
        .next()
        .unwrap();
    for token in [
        "<enabled>false</enabled>",
        "<visible>true</visible>",
        r#"tempo="90" curve="LINEAR""#,
        r#"tempo="120" curve="LINEAR""#,
        "<zoomIterations>-32</zoomIterations>",
        "<snapValue>QUARTER_TRIPLET</snapValue>",
        "<timeUnit>5</timeUnit>",
    ] {
        assert!(timing.contains(token), "{timing}");
    }
    assert!(!xml.contains("pixelSecond"));
}

#[test]
fn identical_current_and_historical_maps_merge_but_conflicts_are_atomic() {
    let map = r#"<timeContext><tempoMap><enabled>false</enabled><visible>true</visible><beatTempoPair beat="0" tempo="90"/><beatTempoPair><beat>4</beat><tempo>120</tempo></beatTempoPair></tempoMap></timeContext>"#;
    let xml = SINE.replace("  <score>\n", &format!("{TEMPO}<score>{map}"));
    let saved = round_trip(&xml);
    assert_eq!(saved.matches("<tempoMap>").count(), 1);
    let mut doc = ProjectDocument::default();
    assert!(doc.load_xml(&saved, "ok", "test").ok);
    for (bad,path) in [
        (xml.replace("120","121"),"/blueData/tempo[1]"),
        (xml.replace("4,0.5","0,0.5"),"/blueData/tempo[1]/line[1]"),
        (xml.replace("<score>", "<score><tempo/>"),"/blueData/tempo[1]"),
        (xml.replace("<score>","<score><timeState><pixelSecond>200</pixelSecond><zoomIterations>31</zoomIterations></timeState>"),"/blueData/score[1]/timeState[1]/pixelSecond[1]"),
    ] {
        let report = doc.load_xml(&bad,"bad","test");
        assert!(!report.ok);
        assert_eq!(report.diagnostics.last().unwrap().issue.path,path);
        assert_eq!(doc.project().unwrap().save_xml(),saved);
    }
}

#[test]
fn standalone_ruler_and_snap_diagnostics_retain_original_paths() {
    let object = SINE
        .split("  <score>\n")
        .nth(1)
        .unwrap()
        .split("  </score>")
        .next()
        .unwrap();
    let old = object.replacen(
        "<startTime ",
        "<timeUnit>5</timeUnit><snapValue>0</snapValue><pixelSecond>200</pixelSecond><startTime ",
        1,
    );
    for origin in [
        ResourceOrigin::Disk,
        ResourceOrigin::Library,
        ResourceOrigin::BlueShare,
    ] {
        let source = ResourceSource {
            kind: ResourceKind::SoundObject,
            origin,
            label: "group".into(),
            id_prefix: "test".into(),
        };
        let result = read_resource_xml(&old, &source);
        assert!(result.report.ok, "{:?}", result.report);
        let issues = &result.report.diagnostics;
        assert_eq!(issues[0].issue.path, "/soundObject/timeUnit[1]");
        assert_eq!(issues[0].issue.code, "P-TIME-STATE-HISTORICAL-RULER");
        assert_eq!(issues[1].issue.code, "P-TIME-STATE-ZERO-SNAP");
        let saved = result.value.unwrap().clone().save_xml();
        assert!(saved.contains("<snapValue>SIXTY_FOURTH</snapValue>"));
        assert!(saved.contains("<zoomIterations>32</zoomIterations>"));
        assert!(saved.contains("<timeUnit>5</timeUnit>"));
        assert_eq!(
            read_resource_xml(&saved, &source).value.unwrap().save_xml(),
            saved
        );
        for token in ["0", "-1", "2147483648", "1.5"] {
            let bad = old.replace(">5<", &format!(">{token}<"));
            let result = read_resource_xml(&bad, &source);
            assert!(result.value.is_none());
            assert_eq!(
                result.report.diagnostics[0].issue.path,
                "/soundObject/timeUnit[1]"
            );
        }
        assert!(
            read_resource_xml(
                &old.replace("<timeUnit>", "<timeState/><timeUnit>"),
                &source
            )
            .value
            .is_none()
        );
    }
}

#[test]
fn absolute_line_uses_authored_beats_and_checks_exact_resolution() {
    let line = r#"<tempo><enabled>true</enabled><line version="2" min="10" max="300" bdresolution="1e400"><linePoint x="0" y="75"/><linePoint x="2.5" y="90"/></line></tempo>"#;
    let xml = SINE.replacen("<score>", &format!("<score>{line}"), 1);
    let saved = round_trip(&xml);
    assert!(saved.contains(r#"tempo="75" curve="LINEAR""#));
    assert!(saved.contains("<csoundBeats>2.5</csoundBeats>"));
    let mut doc = ProjectDocument::default();
    for bad in ["1e-2147483648", " 1 ", ".", "1.2.3"] {
        let report = doc.load_xml(&xml.replace("1e400", bad), "invalid", "test");
        assert!(!report.ok);
        assert_eq!(
            report.diagnostics[0].issue.path,
            "/blueData/score[1]/tempo[1]/line[1]/@bdresolution"
        );
    }
}

#[test]
fn piano_roll_ruler_is_separate_from_score_and_requires_positive_snap() {
    let source = ResourceSource {
        kind: ResourceKind::SoundObject,
        origin: ResourceOrigin::Disk,
        label: "roll".into(),
        id_prefix: "roll".into(),
    };
    let xml = r#"<soundObject type="blue.soundObject.PianoRoll"><timeUnit>10</timeUnit><snapValue>0.5</snapValue><timeDisplay>0</timeDisplay><pixelSecond>128</pixelSecond></soundObject>"#;
    let result = read_resource_xml(xml, &source);
    assert!(result.report.ok, "{:?}", result.report);
    assert_eq!(result.report.diagnostics[0].issue.code, "SL-H06");
    let saved = result.value.unwrap().clone().save_xml();
    for token in [
        "<timeUnit>10</timeUnit>",
        "<snapValueEnum>EIGHTH</snapValueEnum>",
        "<primaryTimeDisplay>TIME</primaryTimeDisplay>",
        "<pixelSecond>128</pixelSecond>",
    ] {
        assert!(saved.contains(token));
    }
    assert_eq!(
        read_resource_xml(&saved, &source).value.unwrap().save_xml(),
        saved
    );
    for (bad, field) in [
        (xml.replace(">10<", ">0<"), "timeUnit"),
        (xml.replace(">0.5<", ">0<"), "snapValue"),
        (
            xml.replace(
                "<snapValue>",
                "<snapValueEnum>HALF</snapValueEnum><snapValue>",
            ),
            "snapValue",
        ),
        (
            xml.replace(
                "<timeDisplay>",
                "<primaryTimeDisplay>BBF</primaryTimeDisplay><timeDisplay>",
            ),
            "timeDisplay",
        ),
    ] {
        let result = read_resource_xml(&bad, &source);
        assert!(result.value.is_none());
        assert_eq!(
            result.report.diagnostics.last().unwrap().issue.path,
            format!("/soundObject/{field}[1]")
        );
    }
}
