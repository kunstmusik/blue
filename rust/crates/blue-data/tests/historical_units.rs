//! SL-H05 uses the same fields in a project and a detached sound object.
use blue_data::project::{
    ProjectDocument, ResourceKind, ResourceOrigin, ResourceSource, read_resource_xml,
};

const SINE: &str = include_str!("../../../fixtures/sine.blue");
const START: &str =
    r#"<startTimeUnit type="BeatTime"><csoundBeats>2.5</csoundBeats></startTimeUnit>"#;
const DURATION: &str =
    r#"<durationUnit type="FrameValue"><frameNumber>123</frameNumber></durationUnit>"#;

fn project(object: &str) -> String {
    SINE.replace("</soundLayer>", &format!("{object}</soundLayer>"))
}

fn source(origin: ResourceOrigin) -> ResourceSource {
    ResourceSource {
        kind: ResourceKind::SoundObject,
        origin,
        label: "historical".into(),
        id_prefix: "legacy".into(),
    }
}

#[test]
fn direct_sound_object_units_round_trip_without_resolving_to_beats() {
    for (kind, fields, base, interval) in [
        (
            "BeatTime",
            "<csoundBeats>2.5</csoundBeats>",
            "BEATS",
            "<csoundBeats>2.5</csoundBeats>",
        ),
        (
            "FrameValue",
            "<frameNumber>123</frameNumber>",
            "FRAME",
            "<frameCount>123</frameCount>",
        ),
        (
            "TimeValue",
            "<hours>1</hours><minutes>2</minutes><seconds>3</seconds><milliseconds>4</milliseconds>",
            "TIME",
            "<hours>1</hours><minutes>2</minutes><seconds>3</seconds><milliseconds>4</milliseconds>",
        ),
    ] {
        let xml = format!(
            r#"<soundObject type="GenericScore"><startTimeUnit type="{kind}">{fields}</startTimeUnit><durationUnit type="{kind}">{fields}</durationUnit><subjectiveDurationUnit type="{kind}">{interval}</subjectiveDurationUnit></soundObject>"#
        );
        for origin in [
            ResourceOrigin::Disk,
            ResourceOrigin::Library,
            ResourceOrigin::BlueShare,
        ] {
            let src = source(origin);
            let saved = read_resource_xml(&xml, &src).value.unwrap().save_xml();
            let compact = saved.split_whitespace().collect::<String>();
            assert!(compact.contains(&format!(r#"<startTimetype="{base}">{fields}</startTime>"#)));
            assert!(compact.contains(&format!(
                r#"<subjectiveDurationtype="{base}">{interval}</subjectiveDuration>"#
            )));
            assert!(!saved.contains("Unit"));
            assert_eq!(
                read_resource_xml(&saved, &src).value.unwrap().save_xml(),
                saved
            );
        }
    }
}

#[test]
fn unit_conflicts_and_unsupported_coordinates_are_atomic() {
    let mut doc = ProjectDocument::default();
    let good = format!(
        r#"<soundObject type="PolyObject" startTime="2.5">{START}{DURATION}</soundObject>"#
    );
    let initial = project(&good);
    let report = doc.load_xml(&initial, "old", "test");
    assert!(report.ok, "{report:?}");
    let saved = doc.project().unwrap().save_xml();
    assert!(saved.contains("<frameCount>123</frameCount>"));
    assert!(!saved.contains("durationUnit"));
    let src = source(ResourceOrigin::Library);
    for (attr, fields) in [
        ("startTime=\"3\"", START),
        ("duration=\"123\"", DURATION),
        (
            "duration=\"0\"",
            r#"<subjectiveDurationUnit type="FrameValue"><frameNumber>0</frameNumber></subjectiveDurationUnit>"#,
        ),
        (
            "",
            r#"<durationUnit type="FrameValue"><frameNumber>1</frameNumber><frameCount>2</frameCount></durationUnit>"#,
        ),
        (
            "",
            r#"<durationUnit type="FrameValue"><frameNumber>9007199254740992</frameNumber></durationUnit>"#,
        ),
        (
            "",
            r#"<durationUnit type="BeatTime"><csoundBeats>-1</csoundBeats></durationUnit>"#,
        ),
        (
            "",
            r#"<startTimeUnit type="TimeValue"><hours>0</hours><minutes>60</minutes><seconds>0</seconds><milliseconds>0</milliseconds></startTimeUnit>"#,
        ),
        (
            "",
            r#"<startTimeUnit type="BeatTime"><csoundBeats>1</csoundBeats><future/></startTimeUnit>"#,
        ),
        ("", r#"<startTimeUnit type="MeasureBeatsTime"/>"#),
        ("", r#"<durationUnit type="SMPTEValue"/>"#),
        (
            "",
            r#"<durationUnit type="BeatTime"><timeUnit/></durationUnit>"#,
        ),
        (
            "",
            r#"<durationUnit type="BeatTime"/><durationUnit type="BeatTime"/>"#,
        ),
    ] {
        let xml = format!(r#"<soundObject type="PolyObject" {attr}>{fields}</soundObject>"#);
        assert!(read_resource_xml(&xml, &src).value.is_none(), "{xml}");
        let report = doc.load_xml(&project(&xml), "bad", "new");
        assert!(!report.ok, "{xml}");
        assert!(
            report
                .diagnostics
                .last()
                .unwrap()
                .issue
                .path
                .contains("Unit["),
            "{report:?}"
        );
        assert_eq!(doc.project().unwrap().save_xml(), saved);
    }
    assert!(doc.load_xml(&saved, "saved", "again").ok);
    assert_eq!(doc.project().unwrap().save_xml(), saved);
}
