use blue_data::project::{HostReply, HostRequest, ProjectDocument};

const SINE: &str = include_str!("../../../fixtures/sine.blue");
const POINTS: &str = r#"<linePoint x="0" y="0"/><linePoint x="0.25" y="1"/>
    <linePoint x="0.25" y="0.5"/><linePoint x="1" y="0"/>"#;

fn zak(at: f64) -> String {
    format!(
        r#"<soundObject type="ZakLineObject"><startTime>{at}</startTime>
        <subjectiveDuration>2</subjectiveDuration><zakSpace>64</zakSpace>
        <zakline channel="3" min="0" max="1" version="2">{POINTS}</zakline>
        <zakline channel="7" min="0" max="1" version="2"/>
        </soundObject>"#
    )
}

fn placed(text: &str) -> String {
    SINE.replace("</soundLayer>", &format!("{text}</soundLayer>"))
}

fn range(xml: &str, start: f64, end: f64) -> String {
    xml.replace(
        "</blueData>",
        &format!(
            "<renderStartTime>{start}</renderStartTime><renderEndTime>{end}</renderEndTime></blueData>"
        ),
    )
}

fn load(xml: &str) -> ProjectDocument {
    let mut document = ProjectDocument::default();
    let report = document.load_xml(xml, "zak.blue", "zak");
    assert!(report.ok, "{report:?}");
    document
}

#[test]
fn poly_test_allocates_private_line_tables_on_each_preview() {
    let xml = placed(&format!(
        r#"<soundObject type="PolyObject"><subjectiveDuration>2</subjectiveDuration>
        <timeBehavior>2</timeBehavior><soundLayer name="Curves">{}</soundLayer></soundObject>"#,
        zak(0.).replace(
            r#"version="2"/>"#,
            r#"version="2"><linePoint x="0" y="0"/><linePoint x="1" y="1"/></zakline>"#
        )
    ));
    let doc = load(&xml);
    let before = doc.project().unwrap().checked_save_xml().unwrap();
    let key = doc.keyed_score_timeline()[0].layers[0].objects[1]
        .key
        .to_opaque_id();
    for _ in 0..2 {
        let notes = doc.test_score_object(&key).unwrap();
        let tables: Vec<_> = notes
            .lines()
            .map(|n| n.split_whitespace().next_back().unwrap())
            .collect();
        assert_eq!(tables, ["1", "2"]);
    }
    assert_eq!(doc.project().unwrap().checked_save_xml().unwrap(), before);
}

#[test]
fn clips_each_curve_at_its_placement_phase_and_reuses_its_resources() {
    let xml = range(&placed(&(zak(0.) + &zak(1.))), 0.5, 1.5).replace(
        "</blueData>",
        "<globalOrcSco><globalOrc>zakinit 1, 8</globalOrc></globalOrcSco></blueData>",
    );
    let doc = load(&xml);
    let before = doc.project().unwrap().checked_save_xml().unwrap();
    let realtime = doc.to_csd().unwrap();
    let disk = doc.to_disk_csd().unwrap();
    for csd in [&realtime, &disk] {
        assert_eq!(csd.matches("zakinit").count(), 1);
        assert!(csd.contains("zakinit 1, 8"));
        assert_eq!(csd.matches("zkw kline, 3").count(), 1);
        assert!(!csd.contains("zkw kline, 7"));
        let table = "f1 0 16384 -7 0 4096 1 0 0.5 12288 0";
        assert_eq!(csd.lines().filter(|line| *line == table).count(), 1);
        assert!(csd.lines().any(|line| line == "i2\t0.0\t1\t0.25\t0.75\t1"));
        assert!(csd.lines().any(|line| line == "i2\t0.5\t0.5\t0\t0.25\t1"));
    }
    assert_eq!(doc.project().unwrap().checked_save_xml().unwrap(), before);
    let reopened = load(&before);
    assert_eq!(reopened.to_csd().unwrap(), realtime);
    assert_eq!(reopened.to_disk_csd().unwrap(), disk);
}

#[test]
fn matching_curve_tables_keep_named_and_zak_voices_distinct() {
    let named = format!(
        r#"<soundObject type="LineObject"><subjectiveDuration>2</subjectiveDuration>
        <line name="zak3" min="0" max="1" version="2">{POINTS}</line></soundObject>"#
    );
    let csd = load(&placed(&(named + &zak(1.)))).to_csd().unwrap();
    assert!(csd.contains("gkzak3\ttablei kphase, p6, 1"));
    assert!(csd.contains("zkw kline, 3"));
    assert_eq!(csd.matches(" 0 16384 -7").count(), 1);
    assert!(!csd.contains("zakinit"));
    assert!(csd.lines().any(|line| line == "i2\t0.0\t2\t0\t1\t1"));
    assert!(csd.lines().any(|line| line == "i3\t1.0\t2\t0\t1\t1"));
}

#[test]
fn partial_transformed_groups_report_the_unavailable_phase_mapping() {
    let group = format!(
        r#"<soundObject type="PolyObject"><subjectiveDuration>4</subjectiveDuration>
        <timeBehavior>0</timeBehavior><soundLayer>{}</soundLayer></soundObject>"#,
        zak(0.),
    );
    let doc = load(&range(&placed(&group), 0.5, 1.5));
    let error = doc.to_csd().unwrap_err();
    assert!(error.path.ends_with("/zakline"), "{error:?}");
    assert!(error.message.contains("transformed group"), "{error:?}");
}

#[test]
fn nested_offset_curve_rebases_exactly_to_the_render_start() {
    let group = format!(
        r#"<soundObject type="PolyObject"><startTime>0.2</startTime><subjectiveDuration>4</subjectiveDuration>
        <timeBehavior>2</timeBehavior><soundLayer>{}</soundLayer></soundObject>"#,
        zak(0.),
    );
    let csd = load(&range(&placed(&group), 0.9, 1.9)).to_csd().unwrap();
    assert!(
        csd.lines().any(|line| line == "i2\t0.0\t1\t0.35\t0.85\t1"),
        "{csd}"
    );
}

#[test]
fn the_render_end_clips_a_curve_that_extends_beyond_its_unscaled_parent() {
    let group = format!(
        r#"<soundObject type="PolyObject"><subjectiveDuration>1</subjectiveDuration>
        <timeBehavior>2</timeBehavior><soundLayer>{}</soundLayer></soundObject>"#,
        zak(0.),
    );
    let xml = range(&placed(&group), 0., 1.5);
    let csd = load(&xml).to_csd().unwrap();
    assert!(
        csd.lines().any(|line| line == "i2\t0.0\t1.5\t0\t0.75\t1"),
        "{csd}"
    );
    for (field, value, onset) in [(4, 0., "0.0"), (2, 0.25, "0.25")] {
        let xml = xml.replace(
            r#"<soundLayer name="Layer 1">"#,
            &format!(
                r#"<soundLayer name="Layer 1"><noteProcessorChain>
                <noteProcessor type="blue.noteProcessor.AddProcessor">
                <pfield>{field}</pfield><value>{value}</value>
                </noteProcessor></noteProcessorChain>"#,
            ),
        );
        let csd = load(&xml).to_csd().unwrap();
        let event = format!("i2\t{onset}\t1.5\t0\t0.75\t1");
        assert!(csd.lines().any(|line| line == event), "{csd}");
    }
}

#[test]
fn a_clipped_transform_still_reports_a_zak_error_when_its_parent_fits() {
    let group = format!(
        r#"<soundObject type="PolyObject"><subjectiveDuration>1</subjectiveDuration>
        <timeBehavior>2</timeBehavior><soundLayer>
        <soundObject type="PolyObject"><subjectiveDuration>2</subjectiveDuration>
        <timeBehavior>0</timeBehavior><soundLayer>{}</soundLayer></soundObject>
        </soundLayer></soundObject>"#,
        zak(0.),
    );
    let csd = load(&range(&placed(&group), 0., 1.5)).to_csd().unwrap_err();
    assert!(csd.path.ends_with("/zakline"), "{csd:?}");
    assert!(csd.message.contains("transformed group"), "{csd:?}");
}

#[test]
fn a_clipped_library_container_reports_a_zak_error_when_its_parent_fits() {
    let group = r#"<soundObject type="PolyObject"><subjectiveDuration>1</subjectiveDuration>
        <timeBehavior>2</timeBehavior><soundLayer>
        <soundObject type="Instance"><subjectiveDuration>2</subjectiveDuration>
        <timeBehavior>0</timeBehavior><soundObjectReference soundObjectLibraryID="container"/>
        </soundObject></soundLayer></soundObject>"#;
    let definition = format!(
        r#"<soundObject type="PolyObject" objRefId="container"><subjectiveDuration>2</subjectiveDuration>
        <timeBehavior>2</timeBehavior><soundLayer>{}</soundLayer></soundObject>"#,
        zak(0.),
    );
    let with_definition = |definition: &str| {
        placed(group).replace(
            "</blueData>",
            &format!("<soundObjectLibrary>{definition}</soundObjectLibrary></blueData>"),
        )
    };
    let xml = with_definition(&definition);
    let csd = load(&xml).to_csd().unwrap();
    assert!(csd.lines().any(|line| line == "i2\t0.0\t2\t0\t1\t1"));
    let error = load(&range(&xml, 0., 1.5)).to_csd().unwrap_err();
    assert!(error.path.ends_with("/zakline"), "{error:?}");
    assert!(
        error.message.contains("unclipped timeline placement"),
        "{error:?}"
    );

    let direct_zak = zak(0.).replace(
        r#"<soundObject type="ZakLineObject">"#,
        r#"<soundObject type="ZakLineObject" objRefId="container">"#,
    );
    let csd = load(&range(&with_definition(&direct_zak), 0., 1.5))
        .to_csd()
        .unwrap();
    assert!(csd.lines().any(|line| line == "i2\t0.0\t1.5\t0\t0.75\t1"));
}

#[test]
fn zak_pattern_steps_clip_independently_and_ignore_the_template_offset() {
    let pattern = format!(
        r#"<patternsLayerGroup><patternBeatsLength>3</patternBeatsLength><patternLayers>
        <patternLayer>{}<patternData>101</patternData></patternLayer>
        </patternLayers></patternsLayerGroup></score>"#,
        zak(7.),
    );
    let xml = SINE.replace("  </score>", &pattern);
    let doc = load(&range(&xml, 0.5, 7.5));
    let before = doc.project().unwrap().checked_save_xml().unwrap();
    let csd = doc.to_csd().unwrap();
    let events = csd
        .lines()
        .filter(|line| line.starts_with("i2\t"))
        .collect::<Vec<_>>();
    assert_eq!(
        events,
        ["i2\t0.0\t1.5\t0.25\t1\t1", "i2\t5.5\t1.5\t0\t0.75\t1"]
    );
    assert_eq!(csd.matches("zkw kline, 3").count(), 1);
    assert_eq!(csd.matches(" 0 16384 -7").count(), 1);
    assert_eq!(doc.project().unwrap().checked_save_xml().unwrap(), before);
}

#[test]
fn a_track_curve_keeps_its_private_voice_and_stays_inside_the_authored_phase() {
    let track = format!(
        r#"<trackLayerGroup uniqueId="tracks"><tracks><track uniqueId="target">
        <instrument type="blue.orchestra.GenericInstrument"><name>Track Voice</name>
        <instrumentText>prints "track voice"</instrumentText></instrument>
        {}</track></tracks></trackLayerGroup></score>"#,
        zak(1.),
    );
    let xml = SINE.replace("  </score>", &track);
    let csd = load(&range(&xml, 1.5, 4.)).to_csd().unwrap();
    assert!(csd.contains("zkw kline, 3"));
    assert!(csd.lines().any(|line| line == "i3\t0.0\t1.5\t0.25\t1\t1"));
}

#[test]
fn a_nested_python_processor_cannot_erase_a_tracks_private_zak_target() {
    let voice = r#"<instrument type="blue.orchestra.GenericInstrument"><name>Track Voice</name>
        <instrumentText>prints "track voice"</instrumentText></instrument>"#;
    let track = format!(
        r#"<trackLayerGroup uniqueId="tracks"><tracks><track uniqueId="target">{voice}
        <soundObject type="PolyObject"><subjectiveDuration>2</subjectiveDuration>
        <timeBehavior>2</timeBehavior><soundLayer><noteProcessorChain>
        <noteProcessor type="blue.noteProcessor.PythonProcessor"><code>pass</code></noteProcessor>
        </noteProcessorChain>{}</soundLayer></soundObject>
        </track></tracks></trackLayerGroup></score>"#,
        zak(0.),
    );
    let xml = SINE.replace("  </score>", &track);
    let mut calls = 0;
    let mut pass_through = |request| {
        let HostRequest::PythonProcessor { notes, .. } = request else {
            panic!("unexpected host request");
        };
        calls += 1;
        Ok(HostReply::Notes { notes })
    };
    let csd = load(&xml.replace(voice, ""))
        .compile_with_host_options(false, true, &mut pass_through)
        .unwrap();
    assert!(
        csd.lines().any(|line| line == "i2\t0.0\t2\t0\t1\t1"),
        "{csd}"
    );
    let error = load(&xml)
        .compile_with_host_options(false, true, &mut pass_through)
        .unwrap_err();
    assert!(error.message.contains("private Zak targets"), "{error:?}");
    assert_eq!(calls, 1);
}
