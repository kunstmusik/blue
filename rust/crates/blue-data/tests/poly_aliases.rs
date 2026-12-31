//! Historical PolyObject attributes share one placement reader across origins.
use blue_data::project::{
    ProjectDocument, ResourceKind, ResourceOrigin, ResourceSource, read_resource_xml,
};

const SINE: &str = include_str!("../../../fixtures/sine.blue");
const OLD: &str = r#"<soundObject type="PolyObject" name="Old" startTime="3" duration="5"/>"#;
const ATTRS: &str = r#"name=" Old &amp; New " startTime="3" duration="5" timeBehavior="REPEAT_CLASSIC" backgroundColor="-1" defaultHeightIndex="2""#;
const CHILDREN: &str = r#"<name> Old &amp; New </name>
<startTime type="BEATS"><csoundBeats>3</csoundBeats></startTime>
<subjectiveDuration type="BEATS"><csoundBeats>5</csoundBeats></subjectiveDuration>
<timeBehavior>1</timeBehavior><backgroundColor>4294967295</backgroundColor>
<defaultHeightIndex>2</defaultHeightIndex>"#;

fn object(attrs: &str, children: &str) -> String {
    format!(r#"<soundObject type="PolyObject" {attrs}>{children}</soundObject>"#)
}

fn place(item: &str) -> String {
    SINE.replace("</soundLayer>", &format!("{item}</soundLayer>"))
}

fn load(xml: &str) -> ProjectDocument {
    let mut doc = ProjectDocument::default();
    let result = doc.load_xml(xml, "poly.blue", "poly");
    assert!(result.ok && result.diagnostics.is_empty(), "{result:?}");
    doc
}

fn save(doc: &ProjectDocument) -> String {
    doc.project().unwrap().checked_save_xml().unwrap()
}

#[test]
fn equivalent_aliases_canonicalize_once_in_projects_and_resources() {
    let attrs = object(ATTRS, "");
    let both = object(ATTRS, CHILDREN);
    let canonical = object("", CHILDREN);
    let expected = save(&load(&place(&canonical)));
    assert!(expected.contains("<backgroundColor>-1</backgroundColor>"));
    assert!(expected.contains("<name> Old &amp; New </name>"));
    for input in [&attrs, &both] {
        let saved = save(&load(&place(input)));
        assert_eq!(saved, expected);
        assert_eq!(save(&load(&saved)), saved);
    }
    for origin in [
        ResourceOrigin::Disk,
        ResourceOrigin::Library,
        ResourceOrigin::BlueShare,
    ] {
        let source = ResourceSource {
            kind: ResourceKind::SoundObject,
            origin,
            label: "poly".into(),
            id_prefix: "poly".into(),
        };
        let normalize = |xml: &str| read_resource_xml(xml, &source).value.unwrap().save_xml();
        let expected = normalize(&canonical);
        assert_eq!(normalize(&attrs), expected);
        assert_eq!(normalize(&both), expected);
        assert_eq!(normalize(&expected), expected);
        let old = normalize(OLD);
        for field in [
            "<name>Old</name>",
            "<csoundBeats>3</csoundBeats>",
            "<csoundBeats>5</csoundBeats>",
        ] {
            assert!(old.contains(field));
        }
    }
}

#[test]
fn score_group_forces_none_only_after_alias_validation() {
    let project = |item: &str| format!("<blueData><score>{item}</score></blueData>");
    let saved = save(&load(&project(OLD)));
    assert!(saved.contains("<timeBehavior>2</timeBehavior>"));
    assert_eq!(save(&load(&saved)), saved);
    let mut doc = load(&project(&object(ATTRS, CHILDREN)));
    assert!(save(&doc).contains("<timeBehavior>2</timeBehavior>"));
    let bad = object(
        ATTRS,
        &CHILDREN.replace(">1</timeBehavior>", ">2</timeBehavior>"),
    );
    let result = doc.load_xml(&project(&bad), "conflict.blue", "conflict");
    assert!(!result.ok);
    assert_eq!(result.diagnostics[0].issue.code, "conflict");
}

#[test]
fn conflicts_and_unrepresentable_values_keep_the_previous_project() {
    let mut doc = load(&place(OLD));
    let saved = save(&doc);
    let state = doc.history_state();
    let source = ResourceSource {
        kind: ResourceKind::SoundObject,
        origin: ResourceOrigin::Disk,
        label: "poly".into(),
        id_prefix: "poly".into(),
    };
    for (attrs, children, path) in [
        (ATTRS, "<name>different</name>", "name[1]"),
        (ATTRS, "<startTime>0</startTime>", "startTime[1]"),
        (
            ATTRS,
            "<subjectiveDuration>6</subjectiveDuration>",
            "subjectiveDuration[1]",
        ),
        (
            ATTRS,
            r#"<subjectiveDuration type="SECONDS"><totalSeconds>5</totalSeconds></subjectiveDuration>"#,
            "subjectiveDuration[1]",
        ),
        (ATTRS, "<timeBehavior>0</timeBehavior>", "timeBehavior[1]"),
        (
            ATTRS,
            "<backgroundColor>1</backgroundColor>",
            "backgroundColor[1]",
        ),
        (
            ATTRS,
            r#"<startTimePosition type="BEATS"><csoundBeats>1</csoundBeats></startTimePosition>"#,
            "startTimePosition[1]",
        ),
        (
            ATTRS,
            r#"<subjectiveDurationTD type="BEATS"><csoundBeats>1</csoundBeats></subjectiveDurationTD>"#,
            "subjectiveDurationTD[1]",
        ),
        (r#"duration="-1""#, "", "@duration"),
        (
            r#"timeBehavior="NOT_SUPPORTED""#,
            "<repeatPoint>1</repeatPoint>",
            "@timeBehavior",
        ),
        (r#"future="keep""#, "", "@future"),
    ] {
        let item = object(attrs, children);
        let report = doc.load_xml(&place(&item), "bad.blue", "bad");
        assert!(!report.ok, "{item}");
        assert!(
            report.diagnostics[0].issue.path.ends_with(path),
            "{report:?}"
        );
        assert_eq!(save(&doc), saved);
        assert_eq!(doc.history_state(), state);
        let resource = read_resource_xml(&item, &source);
        assert!(resource.value.is_none());
        assert_eq!(
            resource.report.diagnostics[0].issue.path,
            format!("/soundObject/{path}")
        );
    }
    let generic = SINE.replace("GenericScore\"", "GenericScore\" duration=\"2\"");
    assert!(!doc.load_xml(&generic, "foreign.blue", "bad").ok);
    assert_eq!(save(&doc), saved);
}
