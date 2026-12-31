use super::{BlueX7, COMMON, Element, LFO, OPERATOR, POINT, Writer};
use crate::project::{
    ProjectDocument, ResourceKind, ResourceOrigin, ResourceSource, read_resource_xml,
};

fn voice_xml(list: Option<&str>) -> String {
    let mut writer = Writer::default();
    writer.open("instrument", &[("type", "blue.orchestra.BlueX7")]);
    writer.leaf("name", "A voice");
    writer.open("algorithmCommonData", &[]);
    for (tag, value) in COMMON[..3].iter().zip([1, 5, 24]) {
        writer.leaf(tag, value);
    }
    for _ in 0..6 {
        writer.leaf("operator", true);
    }
    writer.close("algorithmCommonData");
    writer.open("lfoData", &[]);
    for tag in LFO {
        writer.leaf(tag, 0);
    }
    writer.close("lfoData");
    let points = |writer: &mut Writer| {
        for _ in 0..4 {
            writer.empty(POINT, &[("x", "99"), ("y", "10")]);
        }
    };
    for _ in 0..6 {
        writer.open("operator", &[]);
        for (tag, _) in OPERATOR {
            writer.leaf(tag, 0);
        }
        points(&mut writer);
        writer.close("operator");
    }
    points(&mut writer);
    writer.leaf("csoundPostCode", "out aout");
    writer.close("instrument");
    let xml = writer.finish();
    list.map_or_else(
        || xml.clone(),
        |params| {
            xml.replace(
                "</instrument>",
                &format!("<parameterList>{params}</parameterList></instrument>"),
            )
        },
    )
}

const FEEDBACK: &str = r#"<parameter uniqueId="voice-x7-0" name="common.feedback" label="stale title"
    min="0" max="7" bdresolution="1" automationEnabled="true" curve="STEP" value="7">
  <line version="2" min="0.0" max="7.0" bdresolution="1" color="-125">
    <linePoint x="0" y="2.5"/>
    <linePoint x="1" y="5.2"/>
  </line>
</parameter>"#;

fn read_voice(xml: &str) -> super::Result<BlueX7> {
    BlueX7::read(&Element::parse(xml)?, &mut vec![], "voice")
}

#[test]
fn partial_list_keeps_ids_and_curve_and_fills_without_reusing_saved_ids() {
    let mut voice = read_voice(&voice_xml(Some(FEEDBACK))).unwrap();
    assert_eq!(voice.parameters().len(), 151);
    assert_eq!(voice.parameters()[0].id, "voice-x7-0_");
    let feedback = &voice.parameters()[1];
    assert_eq!(feedback.id, "voice-x7-0");
    assert_eq!(feedback.name, "common.feedback");
    assert_eq!(feedback.automation.fixed, 5.0);
    assert!(feedback.automation.enabled);
    assert_eq!(feedback.automation.curve_name(), "STEP");
    assert_eq!(feedback.automation.points, vec![(0.0, 3.0), (1.0, 5.0)]);
    assert_eq!(feedback.automation.resolution(), 1.0);

    let copy = voice.clone();
    voice.parameters_mut()[1].automation.points[0].1 = 7.0;
    assert_eq!(copy.parameters()[1].automation.points[0].1, 3.0);
}

#[test]
fn standalone_reload_is_stable_across_all_origins() {
    let xml = voice_xml(Some(FEEDBACK));
    for origin in [
        ResourceOrigin::Disk,
        ResourceOrigin::Library,
        ResourceOrigin::BlueShare,
    ] {
        let mut source = ResourceSource {
            kind: ResourceKind::Instrument,
            origin,
            label: "voice.xml".into(),
            id_prefix: "voice".into(),
        };
        let original = read_resource_xml(&xml, &source).value.unwrap().save_xml();
        assert!(original.contains("color=\"-125\""));
        assert!(original.contains("label=\"Feedback\""));
        assert!(original.contains("automationEnabled=\"true\" value=\"5.0\""));
        source.id_prefix = "another-load".into();
        assert_eq!(
            original,
            read_resource_xml(&original, &source)
                .value
                .unwrap()
                .save_xml()
        );
    }
}

#[test]
fn rejects_invalid_domains_and_ambiguous_descriptors() {
    for (bad, diagnostic) in [
        (FEEDBACK.replace("max=\"7\"", "max=\"6\""), "control domain"),
        (
            FEEDBACK.replacen("bdresolution=\"1\"", "bdresolution=\"1.0\"", 1),
            "control resolution",
        ),
        (FEEDBACK.replace("x=\"1\"", "x=\"-1\""), "unordered"),
        (FEEDBACK.replace("y=\"5.2\"", "y=\"NaN\""), "finite numeric"),
        (
            FEEDBACK.replace("common.feedback", "common.unknown"),
            "unknown BlueX7",
        ),
        (
            format!("{FEEDBACK}{}", FEEDBACK.replace("voice-x7-0", "repeated")),
            "duplicate BlueX7",
        ),
    ] {
        let error = read_voice(&voice_xml(Some(&bad))).unwrap_err();
        assert!(error.message.contains(diagnostic), "{}", error.message);
    }
}

#[test]
fn compilation_rejects_unqualified_binding_without_changing_saved_voice() {
    let voice = voice_xml(Some(FEEDBACK));
    let xml = include_str!("../../../../../fixtures/sine.blue").replace(
        "</arrangement>",
        &format!(
            "<instrumentAssignment arrangementId=\"2\" isEnabled=\"true\">{voice}</instrumentAssignment>\
             <instrumentAssignment arrangementId=\"3\" isEnabled=\"true\">{voice}</instrumentAssignment>\
             </arrangement>"
        ),
    );
    let mut doc = ProjectDocument::default();
    let report = doc.load_xml(&xml, "ambiguous.blue", "fixture");
    assert!(report.ok, "{:?}", report.diagnostics);
    let before = doc.project().unwrap().save_xml();
    for error in [
        doc.to_csd().unwrap_err(),
        doc.to_disk_csd().unwrap_err(),
        doc.to_realtime_playback_csd().unwrap_err(),
    ] {
        assert!(
            error
                .to_string()
                .contains("Unqualified automation parameter binding: voice-x7-0")
        );
    }
    assert_eq!(doc.project().unwrap().save_xml(), before);
}

#[test]
fn unsupported_machine_template_reports_error_without_replacing_project() {
    let voice = voice_xml(Some(FEEDBACK));
    let xml = include_str!("../../../../../fixtures/sine.blue").replace(
        "</soundLayer>",
        &format!(
            r#"<soundObject type="blue.soundObject.Machine">
                <startTime type="BEATS"><csoundBeats>0</csoundBeats></startTime>
                <subjectiveDuration type="BEATS"><csoundBeats>2</csoundBeats></subjectiveDuration>
                <outputMode>AUDIO</outputMode>
                <scoreGeneration mode="CSOUND_SCORE" languageType="JAVASCRIPT">
                    <code/><noteText/><commandLine/>
                </scoreGeneration>
                <comment/>{voice}
            </soundObject></soundLayer>"#,
        ),
    );
    let mut doc = ProjectDocument::default();
    let accepted = include_str!("../../../../../fixtures/sine.blue");
    assert!(doc.load_xml(accepted, "accepted.blue", "fixture").ok);
    let before = doc.project().unwrap().save_xml();
    let report = doc.load_xml(&xml, "private.blue", "fixture");
    assert!(!report.ok);
    assert!(
        report.diagnostics[0]
            .issue
            .message
            .contains("Machine template type")
    );
    assert_eq!(doc.project().unwrap().save_xml(), before);
    assert!(doc.to_realtime_playback_csd().is_err());
}
