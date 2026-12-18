use blue_data::project::ProjectDocument;

const SINE: &str = include_str!("../../../../skills/blue-projects/assets/example.blue");

fn load(xml: &str) -> ProjectDocument {
    let mut doc = ProjectDocument::default();
    let report = doc.load_xml(xml, "lines.blue", "test");
    assert!(report.ok, "{:?}", report.diagnostics);
    doc
}

fn place(name: &str, end: f64, at: usize) -> String {
    format!(
        r#"<soundObject type="blue.soundObject.LineObject"><startTime>{at}</startTime><subjectiveDuration>2</subjectiveDuration>
        <line min="0" max="1" name="{name}" version="2"><linePoint x="0" y="0"/><linePoint x="1" y="{end}"/></line>
        </soundObject>"#
    )
}

#[test]
fn independent_line_caches_respect_authored_tables_and_selected_range() {
    let xml = SINE.replace("</soundLayer>", &format!("{}{}{}</soundLayer>", place("gain",1.,0), place("pan",1.,0), place("gain",0.25,1)))
        .replace("</blueData>", "<tables>f1 0 16 10 1</tables><renderStartTime>0.5</renderStartTime><renderEndTime>1.5</renderEndTime></blueData>");
    let doc = load(&xml);
    let saved = doc.project().unwrap().save_xml();
    let csd = doc.to_csd().unwrap();
    assert!(
        csd.contains("f1 0 16 10 1\nf2 0 16384 -7 0 16384 1\n\nf3 0 16384 -7 0 16384 0.25\n"),
        "{csd}"
    );
    assert_eq!(csd.matches("kphase line p4, p3, p5").count(), 2);
    assert_eq!(csd.matches("gkgain\ttablei kphase, p6, 1").count(), 1);
    for note in [
        "i2\t0.0\t1\t0.25\t0.75\t2",
        "i3\t0.0\t1\t0.25\t0.75\t2",
        "i2\t0.5\t0.5\t0\t0.25\t3",
    ] {
        assert!(csd.lines().any(|line| line == note), "{csd}");
    }
    assert_eq!(doc.to_csd().unwrap(), csd);
    assert_eq!(doc.project().unwrap().save_xml(), saved);
    assert_eq!(load(&saved).to_csd().unwrap(), csd);
    for shared in [false, true] {
        let err = doc.to_runtime_score_csd(shared).unwrap_err();
        assert!(err.message.contains("LineObject"), "{err:?}");
    }
}

#[test]
fn invalid_control_name_discards_partial_resources() {
    let xml = SINE.replace(
        "</soundLayer>",
        &format!(
            "{}{}</soundLayer>",
            place("gain", 1., 0),
            place("bad name", 0.25, 1)
        ),
    );
    let doc = load(&xml);
    let saved = doc.project().unwrap().save_xml();
    let error = doc.to_csd().unwrap_err();
    assert!(error.message.contains("control variable"));
    assert_eq!(doc.to_csd().unwrap_err(), error);
    assert_eq!(doc.project().unwrap().save_xml(), saved);
}

#[test]
fn exhausted_instrument_numbers_do_not_leave_orphan_tables() {
    let xml = SINE
        .replace("arrangementId=\"1\"", "arrangementId=\"4294967295\"")
        .replace(
            "</soundLayer>",
            &format!("{}</soundLayer>", place("gain", 1., 0)),
        );
    let doc = load(&xml);
    let saved = doc.project().unwrap().save_xml();
    let error = doc.to_csd().unwrap_err();
    assert!(error.message.contains("timeline instrument"), "{error:?}");
    assert_eq!(doc.to_csd().unwrap_err(), error);
    assert_eq!(doc.project().unwrap().save_xml(), saved);
}

#[test]
fn line_tables_skip_project_and_enabled_instrument_globals_only_during_render() {
    let xml = SINE
        .replace("</soundLayer>", &format!("{}</soundLayer>", place("gain", 1., 0)))
        .replace("</blueData>", "<globalOrcSco><globalSco>f 1 0 16 10 1</globalSco></globalOrcSco></blueData>")
        .replace("</instrument>", "<globalSco>f2 0 16 10 1</globalSco><globalOrc>giWave ftgen -3, 0, 16, 10, 1</globalOrc></instrument>")
        .replace("</arrangement>", r#"<instrumentAssignment arrangementId="8" isEnabled="false">
            <instrument type="blue.orchestra.GenericInstrument" enabled="true">
              <globalSco>f4 0 16 10 1</globalSco>
              <globalOrc>giUnused ftgen 4, 0, 16, 10, 1</globalOrc>
            </instrument>
          </instrumentAssignment></arrangement>"#);
    let doc = load(&xml);
    for csd in [doc.to_csd().unwrap(), doc.to_disk_csd().unwrap()] {
        for text in [
            "f 1 0 16 10 1",
            "f2 0 16 10 1",
            "giWave ftgen -3",
            "f4 0 16384 -7 0 16384 1",
        ] {
            assert!(csd.contains(text), "{csd}");
        }
        assert!(!csd.contains("giUnused") && !csd.contains("f4 0 16 10 1"));
    }
    assert_eq!(doc.project().unwrap().table_numbers().next(), Some(1));
}

#[test]
fn fractional_window_retains_the_exact_onset_and_clamps_phase() {
    let line = place("gain", 1., 0).replace("<startTime>0", "<startTime>0.2");
    let xml = SINE
        .replace("</soundLayer>", &format!("{line}</soundLayer>"))
        .replace(
            "</blueData>",
            "<renderStartTime>0.9</renderStartTime><renderEndTime>4</renderEndTime></blueData>",
        );
    let csd = load(&xml).to_csd().unwrap();
    let note = csd
        .lines()
        .find(|l| l.starts_with("i2\t0.0\t"))
        .expect("clipped event");
    assert!(note.ends_with("\t0.35\t1\t1"), "{note}");
}

#[test]
fn line_phases_survive_instance_and_pattern_placement() {
    let line = place("gain", 1., 0);
    let selected = SINE.replace(
        "</blueData>",
        "<renderStartTime>1</renderStartTime><renderEndTime>1.5</renderEndTime></blueData>",
    );
    let pattern = selected.replace("  </score>", &format!(r#"<patternsLayerGroup name="Parts"><patternBeatsLength>4</patternBeatsLength><patternLayers><patternLayer name="Control">{line}<patternData>11</patternData></patternLayer></patternLayers></patternsLayerGroup></score>"#));
    let instance = selected.replace("\n  <score>", &format!("<soundObjectLibrary>{}</soundObjectLibrary><score>", line.replace("<soundObject ", "<soundObject objRefId=\"ctl\" ")))
        .replace("</soundLayer>", r#"<soundObject type="blue.soundObject.Instance"><subjectiveDuration>2</subjectiveDuration><soundObjectReference soundObjectLibraryID="ctl"/></soundObject></soundLayer>"#);
    for xml in [&pattern, &instance] {
        let csd = load(xml).to_csd().unwrap();
        let notes: Vec<_> = csd.lines().filter(|l| l.starts_with("i2\t")).collect();
        assert_eq!(notes, ["i2\t0.0\t0.5\t0.5\t0.75\t1"], "{csd}");
    }
    let silent = load(&pattern.replace(">11</patternData>", ">00</patternData>"));
    assert!(!silent.to_csd().unwrap().contains("kphase line"));
    let invalid = instance.replace(
        "<soundObjectReference ",
        "<timeBehavior>3</timeBehavior><soundObjectReference ",
    );
    assert!(
        load(&invalid)
            .to_csd()
            .unwrap_err()
            .message
            .contains("instance timing")
    );
}

#[test]
fn fixed_orchestra_table_remains_reserved_across_line_objects() {
    let xml = SINE.replace("</blueData>", "<globalOrcSco><globalOrc>giTab ftgen 2, 0, 16, 10, 1</globalOrc></globalOrcSco></blueData>")
        .replace("</soundLayer>", &format!("{}{}</soundLayer>", place("gain",1.,0), place("pan",0.5,0)));
    let csd = load(&xml).to_csd().unwrap();
    assert!(csd.contains("f1 0 16384 -7"));
    assert!(csd.contains("f3 0 16384 -7"));
    let bad = xml.replace("x=\"1\"", "x=\"131072\"");
    assert!(load(&bad).to_csd().unwrap_err().message.contains("GEN07"));
}

#[test]
fn sentinel_is_never_a_library_target() {
    let line = place("gain", 1., 0).replace("<soundObject ", "<soundObject objRefId=\"null\" ");
    let xml = SINE.replace("\n  <score>", &format!("<soundObjectLibrary>{line}</soundObjectLibrary><score>"))
        .replace("</soundLayer>", r#"<soundObject type="blue.soundObject.Instance"><soundObjectReference soundObjectLibraryID="null"/></soundObject></soundLayer>"#);
    let doc = load(&xml);
    assert!(!doc.to_csd().unwrap().contains("kphase line"));
    let refer = r#"<soundObject type="blue.soundObject.Instance" objRefId="null"><soundObjectReference soundObjectLibraryID="null"/></soundObject>"#;
    let doc = load(&xml.replace(&line, refer));
    assert!(
        doc.compile_with_host_options(false, true, &mut |_| panic!("no host calls"))
            .is_ok()
    );
}

#[test]
fn reserve_expanded_assignments_before_allocating_tables() {
    for global in [
        "<globalSco>f&lt;INSTR_ID&gt; 0 16 10 1</globalSco>",
        "<globalOrc>giWave ftgen &lt;INSTR_NAME&gt;, 0, 16, 10, 1</globalOrc>",
    ] {
        let xml = SINE
            .replace("</instrument>", &format!("{global}</instrument>"))
            .replace(
                "</soundLayer>",
                &format!("{}</soundLayer>", place("gain", 1., 0)),
            );
        let csd = load(&xml).to_csd().unwrap();
        assert!(csd.contains("f2 0 16384 -7"), "{csd}");
    }
}

#[test]
fn unsupported_clipped_group_diagnoses_before_filtering_out_the_line() {
    let poly = format!(
        r#"<soundObject type="blue.soundObject.PolyObject"><timeBehavior>0</timeBehavior>
    <subjectiveDuration>4</subjectiveDuration><soundLayer>{}</soundLayer></soundObject>"#,
        place("gain", 1., 0)
    );
    let xml = SINE.replace("</soundLayer>", &format!("{poly}</soundLayer>"));
    assert!(load(&xml).to_csd().unwrap().contains("kphase line"));
    let selected = xml.replace(
        "</blueData>",
        "<renderStartTime>2</renderStartTime><renderEndTime>3</renderEndTime></blueData>",
    );
    assert!(
        load(&selected)
            .to_csd()
            .unwrap_err()
            .message
            .contains("transformed group")
    );
    let pattern = SINE.replace("  </score>", &format!(r#"<patternsLayerGroup name="Parts"><patternBeatsLength>4</patternBeatsLength><patternLayers><patternLayer name="Control">{poly}<patternData>11</patternData></patternLayer></patternLayers></patternsLayerGroup></score>"#));
    assert!(
        load(&pattern)
            .to_csd()
            .unwrap_err()
            .message
            .contains("transformed group")
    );
}
