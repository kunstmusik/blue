use blue_data::project::ProjectDocument;

const SINE: &str = include_str!("../../../../skills/blue-projects/assets/example.blue");

fn machine(at: &str) -> String {
    format!(
        r#"<soundObject type="Machine"><outputMode>AUDIO</outputMode>
        <startTime>{at}</startTime><subjectiveDuration>2</subjectiveDuration>
        <instrument type="blue.orchestra.BlueSynthBuilder"><name>Private</name>
          <instrumentText>kGain = &lt;gain&gt;</instrumentText>
          <graphicInterface><bsbObject type="blue.orchestra.blueSynthBuilder.BSBGroup">
            <bsbObject type="blue.orchestra.blueSynthBuilder.BSBHSlider" uniqueId="slider">
              <objectName>gain</objectName><automationAllowed>true</automationAllowed><value>0.25</value>
            </bsbObject></bsbObject></graphicInterface>
          <parameterList><parameter uniqueId="same" name="gain" min="0" max="1" value="0.25" automationEnabled="true">
            <line min="0" max="1" version="2"><linePoint x="0" y="0"/><linePoint x="0.5" y="1"/><linePoint x="1" y="0"/></line>
          </parameter></parameterList>
        </instrument>
        <scoreGeneration mode="CSOUND_SCORE" languageType="JAVASCRIPT"><code/><noteText/><commandLine/></scoreGeneration>
        <comment/></soundObject>"#
    )
}

fn load(xml: &str) -> ProjectDocument {
    let mut doc = ProjectDocument::default();
    let report = doc.load_xml(xml, "machine.blue", "machine");
    assert!(report.ok, "{:?}", report.diagnostics);
    doc
}

fn layer(voices: &str) -> String {
    SINE.replace("</soundLayer>", &format!("{voices}</soundLayer>"))
}

#[test]
fn private_owners_are_disposable_and_placement_specific() {
    let doc = load(&layer(&(machine("0") + &machine("1"))));
    let before = doc.project().unwrap().save_xml();
    let rendered = doc.to_realtime_playback_csd().unwrap();
    let p = &rendered.parameters;
    assert_eq!(p.len(), 2);
    assert_ne!(p[0].unique_id, p[1].unique_id);
    assert_eq!(p[0].points, [(0., 0.), (1., 1.), (2., 0.)]);
    assert_eq!(p[1].points, [(1., 0.), (2., 1.), (3., 0.)]);
    for i in 0..2 {
        assert!(
            rendered
                .csd_text
                .contains(&format!("kGain = gk_blue_auto{i}"))
        );
    }
    let live = doc.to_blue_live_csd().unwrap();
    assert!(live.parameters.is_empty());
    assert!(!live.csd_text.contains("kGain"));
    assert_eq!(live.midi_instrument_targets.len(), 1);
    for shared in [false, true] {
        assert!(doc.to_runtime_score_csd(shared).is_err());
    }
    assert_eq!(
        doc.to_disk_csd().unwrap(),
        load(&before).to_disk_csd().unwrap()
    );
    assert_eq!(doc.project().unwrap().save_xml(), before);
}

#[test]
fn clipped_envelope_uses_authored_origin_and_exact_window_start() {
    let xml = layer(&machine("0.2")).replace(
        "</blueData>",
        "<renderStartTime>0.9</renderStartTime><renderEndTime>1.7</renderEndTime></blueData>",
    );
    let doc = load(&xml);
    let playback = doc.to_realtime_playback_csd().unwrap();
    assert!(
        playback.csd_text.contains("i2\t0.0\t0.8"),
        "{}",
        playback.csd_text
    );
    let p = &playback.parameters[0];
    assert_eq!(p.points.len(), 3);
    assert_eq!(p.points[0].0, 0.9);
    assert_eq!(p.points[2].0, 1.7);
    for ((at, value), (x, y)) in p.points.iter().zip([(0.9, 0.7), (1.2, 1.), (1.7, 0.5)]) {
        assert!((at - x).abs() < 1e-12 && (value - y).abs() < 1e-12);
    }
    assert!((p.value - 0.7).abs() < 1e-12);
    let masked = load(
        &xml.replace("<renderStartTime>0.9", "<renderStartTime>3")
            .replace("<renderEndTime>1.7", "<renderEndTime>4"),
    );
    assert!(
        masked
            .to_realtime_playback_csd()
            .unwrap()
            .parameters
            .is_empty()
    );
}

#[test]
fn unsupported_voice_contexts_and_inactive_sources_are_atomic() {
    let poly = format!(
        r#"<soundObject type="blue.soundObject.PolyObject"><timeBehavior>0</timeBehavior>
        <subjectiveDuration>3</subjectiveDuration><soundLayer>{}</soundLayer></soundObject>"#,
        machine("0")
    );
    let both = machine("0").replace(">AUDIO<", ">BOTH<").replace(
        "<noteText/>",
        "<noteText>i&lt;MACHINE_ID&gt; 0 1</noteText>",
    );
    let always = machine("0").replace(
        "</instrument>",
        "<alwaysOnInstrumentText>kA = 1</alwaysOnInstrumentText></instrument>",
    );
    for (voice, reason) in [
        (poly, "untransformed"),
        (both, "Audio output"),
        (always, "always-on"),
    ] {
        let xml = layer(&voice);
        let doc = load(&xml);
        let before = doc.project().unwrap().save_xml();
        let error = doc.to_csd().unwrap_err();
        assert!(error.message.contains(reason), "{error:?}");
        assert_eq!(doc.to_csd().unwrap_err(), error);
        assert_eq!(doc.project().unwrap().save_xml(), before);
        let silent = load(&xml.replace("<soundLayer name=", "<soundLayer muted=\"true\" name="));
        assert!(
            silent
                .to_realtime_playback_csd()
                .unwrap()
                .parameters
                .is_empty()
        );
    }
}

#[test]
fn nested_envelopes_obey_the_outer_render_bounds() {
    let group = format!(
        r#"<soundObject type="blue.soundObject.PolyObject">
        <startTime>0.2</startTime><subjectiveDuration>1</subjectiveDuration><timeBehavior>2</timeBehavior>
        <soundLayer>{}</soundLayer></soundObject>"#,
        machine("0")
    );
    let selected = layer(&group).replace(
        "</blueData>",
        "<renderStartTime>0.9</renderStartTime><renderEndTime>1.5</renderEndTime></blueData>",
    );
    let playback = load(&selected).to_realtime_playback_csd().unwrap();
    assert!(
        playback.csd_text.contains("i2\t0.0\t0.6"),
        "{}",
        playback.csd_text
    );
    let points = &playback.parameters[0].points;
    assert_eq!((points[0].0, points.last().unwrap().0), (0.9, 1.5));

    let root = layer(&machine("0"))
        .replacen("<csoundBeats>0", "<csoundBeats>1", 1)
        .replace(
            "</blueData>",
            "<renderEndTime>1.5</renderEndTime></blueData>",
        );
    let playback = load(&root).to_realtime_playback_csd().unwrap();
    assert_eq!(playback.parameters[0].points, [(1., 0.), (1.5, 0.5)]);
    assert!(playback.csd_text.contains("i2\t1.0\t0.5"));
    let clipped = root.replace(
        "<renderEndTime>1.5",
        "<renderStartTime>1.5</renderStartTime><renderEndTime>2.25",
    );
    let playback = load(&clipped).to_realtime_playback_csd().unwrap();
    assert!(playback.csd_text.contains("i2\t0.0\t0.75"));
    assert_eq!(
        playback.parameters[0].points,
        [(1.5, 0.5), (2., 1.), (2.25, 0.75)]
    );
}

#[test]
fn diagnose_private_global_table_collisions_in_either_order() {
    let line = r#"<soundObject type="blue.soundObject.LineObject"><subjectiveDuration>1</subjectiveDuration>
        <line name="tempo" min="0" max="1" version="2"><linePoint x="0" y="0"/><linePoint x="1" y="1"/></line></soundObject>"#;
    for global in [
        "<globalSco>f1 0 16 10 1</globalSco>",
        "<globalOrc>giTable ftgen 1, 0, 16, 10, 1</globalOrc>",
        "<globalOrc>giTable = ftgen(1, 0, 16, 10, 1)</globalOrc>",
    ] {
        let voice = machine("0").replace("</instrument>", &format!("{global}</instrument>"));
        for body in [format!("{line}{voice}"), format!("{voice}{line}")] {
            let doc = load(&layer(&body));
            let before = doc.project().unwrap().save_xml();
            assert!(
                doc.to_csd()
                    .unwrap_err()
                    .message
                    .contains("table conflicts")
            );
            assert_eq!(doc.project().unwrap().save_xml(), before);
        }
    }
}

#[test]
fn off_window_machine_does_not_request_a_string_channel() {
    let xml = layer(&machine("0")).replace(
        "</bsbObject></bsbObject>",
        r#"</bsbObject>
        <bsbObject type="blue.orchestra.blueSynthBuilder.BSBFileSelector" uniqueId="file">
          <objectName>sample</objectName><fileName>media.wav</fileName>
          <textFieldWidth>222</textFieldWidth><stringChannelEnabled>true</stringChannelEnabled>
        </bsbObject></bsbObject>"#,
    );
    assert!(
        load(&xml)
            .to_csd()
            .unwrap_err()
            .message
            .contains("string channels")
    );
    let selected = xml.replace(
        "</blueData>",
        "<renderStartTime>3</renderStartTime><renderEndTime>4</renderEndTime></blueData>",
    );
    let playback = load(&selected).to_realtime_playback_csd().unwrap();
    assert!(playback.parameters.is_empty());
    assert!(!playback.csd_text.contains("kGain"));
}

#[test]
fn preflight_finds_a_scaled_away_source_before_window_filtering() {
    let poly = format!(
        r#"<soundObject type="blue.soundObject.PolyObject"><timeBehavior>0</timeBehavior>
        <subjectiveDuration>8</subjectiveDuration><soundLayer>{}</soundLayer></soundObject>"#,
        machine("0")
    );
    let xml = layer(&poly)
        .replace("<csoundBeats>4", "<csoundBeats>8")
        .replace(
            "</blueData>",
            "<renderStartTime>4</renderStartTime><renderEndTime>5</renderEndTime></blueData>",
        );
    let doc = load(&xml);
    assert!(doc.to_csd().unwrap_err().message.contains("untransformed"));
    let muted = xml.replace("<soundLayer>", "<soundLayer muted=\"true\">");
    assert!(load(&muted).to_csd().is_ok());
}
