//! The same original project version gates the 2.1.10 and 2.3.0 migrations.
use blue_data::project::ProjectDocument;

const ORCHESTRA: &str =
    "<globalOrcSco><globalOrc>;before\n0dbfs = 0.5 ; old\n;after\n</globalOrc></globalOrcSco>";
const GROUP: &str = r#"<soundObject type="blue.soundObject.PolyObject"><name>Group</name><pixelSecond>50</pixelSecond></soundObject>"#;
const PATTERN: &str = r#"<score><patternsLayerGroup><patternLayer name="First" solo="true"><patternData>0101</patternData></patternLayer></patternsLayerGroup></score>"#;

const BOTH: &[Option<&str>] = &[
    None,
    Some("2"),
    Some("2.1"),
    Some("2.1.9"),
    Some("2.1.10_beta"),
    Some("2.1.10_dev"),
];
const WRAP: &[Option<&str>] = &[
    Some("2.1.10"),
    Some("2.1.11"),
    Some("2.2.9"),
    Some("2.3.0_beta1"),
    Some("2.3.0_dev"),
];
const NEITHER: &[Option<&str>] = &[
    Some("2.3"),
    Some("2.3.0"),
    Some("2.3.1"),
    Some("2.7.4_dev"),
    Some("4294967295.0.0"),
];

fn input(version: Option<&str>, body: &str) -> String {
    let attr = version.map_or_else(String::new, |v| format!(r#" version="{v}""#));
    format!("<blueData{attr}>{body}</blueData>")
}

fn canonical(xml: &str) -> String {
    let mut doc = ProjectDocument::default();
    let report = doc.load_xml(xml, "historical.blue", "first");
    assert!(
        report.ok && report.diagnostics.is_empty(),
        "{xml}: {report:?}"
    );
    let saved = doc.project().unwrap().checked_save_xml().unwrap();
    let mut fresh = ProjectDocument::default();
    let reopened = fresh.load_xml(&saved, "canonical.blue", "second");
    assert!(
        reopened.ok && reopened.diagnostics.is_empty(),
        "{xml}: {reopened:?}"
    );
    assert_eq!(fresh.project().unwrap().save_xml(), saved, "{xml}");
    saved
}

fn reject(xml: &str, code: &str, path: &str) {
    let mut doc = ProjectDocument::default();
    assert!(doc.load_xml("<blueData/>", "previous.blue", "previous").ok);
    let previous = doc.project().unwrap().save_xml();
    let report = doc.load_xml(xml, "rejected.blue", "candidate");
    assert!(!report.ok, "{xml}");
    let first = &report.diagnostics[0].issue;
    assert_eq!(
        (first.code.as_str(), first.path.as_str()),
        (code, path),
        "{xml}: {report:?}"
    );
    assert_eq!(doc.project().unwrap().save_xml(), previous, "{xml}");
}

fn check_full_scale(saved: &str, lift: bool) {
    let (enabled, value, text) = if lift {
        ("true", "0.5", ";before\n;after\n")
    } else {
        ("false", "1", ";before\n0dbfs = 0.5 ; old\n;after\n")
    };
    for (tag, expected) in [
        ("globalOrc", text),
        ("useZeroDbFS", enabled),
        ("diskUseZeroDbFS", enabled),
        ("zeroDbFS", value),
        ("diskZeroDbFS", value),
    ] {
        assert!(
            saved.contains(&format!("<{tag}>{expected}</{tag}>")),
            "{tag}: {saved}"
        );
    }
}

#[test]
fn root_group_and_full_scale_use_the_original_version_in_either_order() {
    for &version in BOTH.iter().chain(WRAP) {
        let forward = canonical(&input(version, &format!("{ORCHESTRA}{GROUP}")));
        let reverse = canonical(&input(version, &format!("{GROUP}{ORCHESTRA}")));
        assert_eq!(forward, reverse, "{version:?}");
        check_full_scale(&forward, BOTH.contains(&version));
        assert!(!forward.contains("pixelSecond"));
        let (_, score) = forward.split_once("<score ").unwrap();
        let (state, group) = score
            .split_once(r#"<soundObject type="blue.soundObject.PolyObject">"#)
            .unwrap();
        assert!(state.contains("<zoomIterations>-32</zoomIterations>"));
        let (group, _) = group.split_once("</score>").unwrap();
        assert!(group.contains("<name>Group</name>"));
        assert!(group.contains("<zoomIterations>0</zoomIterations>"));
    }
}

#[test]
fn release_orchestra_text_and_existing_score_are_checked_independently() {
    for &version in BOTH.iter().chain(WRAP).chain(NEITHER) {
        check_full_scale(
            &canonical(&input(version, ORCHESTRA)),
            BOTH.contains(&version),
        );
        if NEITHER.contains(&version) {
            for body in [format!("{GROUP}{ORCHESTRA}"), format!("{ORCHESTRA}{GROUP}")] {
                reject(&input(version, &body), "member", "/blueData/soundObject[1]");
            }
            reject(
                &input(version, PATTERN),
                "member",
                "/blueData/score[1]/patternsLayerGroup[1]/patternLayer[1]",
            );
        } else {
            let saved = canonical(&input(version, PATTERN));
            let (_, layers) = saved.split_once("<patternLayers>").unwrap();
            let (layers, _) = layers.split_once("</patternLayers>").unwrap();
            assert!(layers.contains(r#"<patternLayer name="First""#));
            assert!(layers.contains("<patternData>0101000000000000</patternData>"));
        }
    }
}

fn mixed_failures() -> String {
    GROUP.replace("PolyObject", "GenericScore") + &ORCHESTRA.replace("; old", "\n0dbfs = 1")
}

#[test]
fn migration_order_controls_the_first_error_even_with_the_bad_group_first() {
    let body = mixed_failures();
    for &version in BOTH {
        reject(
            &input(version, &body),
            "conflict",
            "/blueData/globalOrcSco[1]/globalOrc[1]",
        );
    }
    for &version in WRAP {
        reject(
            &input(version, &body),
            "type",
            "/blueData/soundObject[1]/@type",
        );
    }
    for &version in NEITHER {
        reject(&input(version, &body), "member", "/blueData/soundObject[1]");
    }
}

#[test]
fn invalid_versions_fail_before_either_migration() {
    let bodies = [
        format!("{GROUP}{ORCHESTRA}"),
        format!("{ORCHESTRA}{GROUP}"),
        ORCHESTRA.to_owned(),
        PATTERN.to_owned(),
        mixed_failures(),
    ];
    for version in [
        "",
        " ",
        "2..3",
        "2.3.0.1",
        "2.7.4_dev1",
        "2.7.4_preview",
        "-2.3.0",
        "+2.3.0",
        " 2.3.0",
        "2.3.0 ",
        // Rust bounds components at u32::MAX. TypeScript accepts this token.
        "4294967296.0.0",
    ] {
        for body in &bodies {
            reject(&input(Some(version), body), "value", "/blueData/@version");
        }
    }
}
