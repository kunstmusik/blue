use blue_data::project::{
    CsdOptions, EngineControl, EngineControlPolicy, EngineCurve, HostReply, HostRequest,
    ProjectDocument,
};
use std::collections::HashMap;

const GAIN: &str = include_str!("../../../fixtures/automation-gain.blue");
const RANGE: &str = "<renderStartTime>3</renderStartTime><renderEndTime>3.5</renderEndTime>";

fn load(xml: &str) -> ProjectDocument {
    let mut doc = ProjectDocument::default();
    let result = doc.load_xml(xml, "gain.blue", "test");
    assert!(result.ok, "{result:?}");
    doc
}

fn automate(points: &str, resolution: &str, curve: &str) -> String {
    GAIN.replace(
        r#"bdresolution="-1" automationEnabled="false""#,
        &format!(r#"bdresolution="{resolution}" automationEnabled="true" curve="{curve}""#),
    )
    .replace(
        r#"<linePoint x="0" y="-6"/><linePoint x="2" y="-6"/>
          <linePoint x="4" y="-18"/><linePoint x="6" y="-18"/>"#,
        points,
    )
}

fn curve_xml(resolution: &str) -> String {
    automate(
        r#"<linePoint x="0" y="-6"/><linePoint x="2" y="-6"/>
           <linePoint x="4" y="-18"/><linePoint x="6" y="-18"/>"#,
        resolution,
        "LINEAR",
    )
}

fn range(xml: &str, fields: &str) -> String {
    xml.replace("</blueData>", &format!("{fields}</blueData>"))
}

fn map(xml: &str, points: &str) -> String {
    xml.replace(
        "<score>\n    <soundObject",
        &format!(
            "<score>\n<timeContext><tempoMap><enabled>true</enabled>{points}</tempoMap></timeContext>\n    <soundObject"
        ),
    )
}

fn global(xml: &str, contents: &str) -> String {
    xml.replace(
        "  <arrangement>",
        &format!("<globalOrcSco><globalSco>{contents}</globalSco></globalOrcSco>\n  <arrangement>"),
    )
}

fn gain(controls: &[EngineControl]) -> &EngineControl {
    controls
        .iter()
        .find(|control| control.parameter_id == "study-gain")
        .unwrap()
}

#[test]
fn binds_the_unique_owner_and_exact_decimal_without_changing_numeric_playback() {
    for (authored, exact, numeric) in [
        ("0.2500", "0.2500", 0.25),
        ("-0.500", "-0.500", -0.5),
        ("1E+1", "1E+1", 10.0),
    ] {
        let doc = load(&curve_xml(authored));
        let plan = doc.to_realtime_engine_plan().unwrap();
        let inventory = doc.automation_snapshot();
        let legacy = doc.to_realtime_playback_csd().unwrap();
        assert_eq!(
            serde_json::to_value(&legacy).unwrap(),
            serde_json::to_value(&plan.playback).unwrap()
        );
        assert_eq!(plan.document, inventory.document);
        assert_eq!(plan.revision, inventory.revision);
        let control = gain(&plan.controls);
        let parameter = inventory
            .parameters
            .iter()
            .find(|p| p.id == "study-gain")
            .unwrap();
        let playback = legacy
            .parameters
            .iter()
            .find(|p| p.unique_id == "study-gain")
            .unwrap();
        assert_eq!((control.min, control.max), (-96., 12.));
        assert_eq!(control.owner, parameter.owner);
        assert_eq!(control.channel, playback.compilation_var_name);
        assert_eq!(control.policy, EngineControlPolicy::Continuous);
        assert_eq!(control.resolution, exact);
        assert!(control.has_canonical_resolution());
        assert_eq!(playback.resolution, numeric);
        assert!(control.manual_locked);
    }
}

#[test]
fn host_playback_binds_returned_score_instrument_and_meters_in_compile_order() {
    let xml = range(
        &map(
            &curve_xml("0.2500"),
            r#"<tempoPoint beat="0" tempo="120"/>"#,
        ),
        "<renderStartTime>1</renderStartTime>",
    )
    .replace("GenericInstrument", "PythonInstrument")
    .replace(
        "GenericScore\"",
        "PythonObject\" onLoadProcessable=\"true\"",
    )
    .replace(
        "<score>i1 0 6</score>",
        "<pythonCode>first</pythonCode>",
    )
    .replace(
        "<soundLayer name=\"Layer 2\"/>",
        r#"<soundLayer name="Layer 2"><soundObject type="blue.soundObject.PythonObject" onLoadProcessable="true">
           <startTime>2</startTime><subjectiveDuration>2</subjectiveDuration>
           <pythonCode>second</pythonCode>
           </soundObject></soundLayer>"#,
    );
    let mut doc = load(&xml);
    let before = doc.project().unwrap().save_xml();
    let mut requests = Vec::new();
    let options = CsdOptions {
        emit_metering: true,
    };
    let plan = doc
        .compile_playback_with_host(true, &HashMap::new(), options, &mut |request| {
            let HostRequest::Script {
                language,
                phase,
                code,
                ..
            } = request
            else {
                panic!("{request:?}");
            };
            assert_eq!(language, "python");
            let text = match (phase.as_str(), code.as_str()) {
                ("onLoad", _) => "",
                ("score", "first") => "i1 2 1 11",
                ("score", "second") => "i1 0 1 22",
                ("instrument", _) => "aHosted poscil 0.3, 440\nblueMixerOut aHosted, aHosted",
                _ => panic!("Unexpected {phase}: {code}"),
            };
            requests.push((
                phase,
                if code.starts_with("aTone") {
                    "voice".into()
                } else {
                    code
                },
            ));
            Ok(HostReply::Text { text: text.into() })
        })
        .unwrap();
    assert_eq!(
        requests
            .iter()
            .map(|(phase, code)| (phase.as_str(), code.as_str()))
            .collect::<Vec<_>>(),
        [
            ("onLoad", "first"),
            ("onLoad", "second"),
            ("score", "first"),
            ("score", "second"),
            ("instrument", "voice")
        ],
    );
    let csd = &plan.playback.csd_text;
    assert!(csd.contains("t 0 120.0"), "{csd}");
    assert!(csd.contains("i1\t3.0\t2\t11"), "{csd}");
    assert!(csd.contains("i1\t1.0\t2\t22"), "{csd}");
    assert!(csd.contains("aHosted poscil 0.3, 440"), "{csd}");
    let control = gain(&plan.controls);
    assert_eq!(control.resolution, "0.2500");
    assert!(csd.contains(&format!(r#"{0} chnexport "{0}", 3"#, control.channel)));
    assert_eq!(plan.playhead(0.5), 2.0);
    assert_eq!(
        control.automation.as_ref().unwrap().points,
        [(0., -6.), (0.5, -6.), (1.5, -18.), (2.5, -18.)]
    );
    let meters = plan.playback.meter_binding_map.as_ref().unwrap();
    assert_eq!(meters.nchnls, 2);
    assert_eq!(meters.entries.len(), 2);
    for entry in &meters.entries {
        for lane in 0..meters.nchnls {
            for quantity in ["rms", "peak"] {
                let name = format!("\"bm_meter_{quantity}_{}_{lane}\"", entry.csd_key);
                assert_eq!(csd.matches(&name).count(), 2, "{name}");
            }
        }
    }
    assert_eq!(doc.project().unwrap().save_xml(), before);

    let error = doc
        .compile_playback_with_host(true, &HashMap::new(), options, &mut |_| {
            Err("unavailable".into())
        })
        .unwrap_err();
    assert!(error.message.contains("python onLoad: unavailable"));
    assert_eq!(doc.project().unwrap().save_xml(), before);
    assert!(!doc.load_xml("<", "invalid.blue", "test").ok);
    assert!(
        doc.compile_playback_with_host(true, &HashMap::new(), options, &mut |_| panic!(
            "invalid load"
        ))
        .is_err()
    );
}

#[test]
fn cut_keeps_the_next_endpoint_and_fresh_passes_rebase() {
    let xml = curve_xml("-1");
    let plan = load(&range(&xml, RANGE)).to_realtime_engine_plan().unwrap();
    let control = gain(&plan.controls);
    assert_eq!(control.value, -12.);
    assert_eq!(
        control.automation.as_ref().unwrap().points,
        [(0., -12.), (1., -18.)]
    );
    assert_eq!(plan.playhead(0.25), 3.25);

    let fresh = load(&xml).to_realtime_engine_plan().unwrap();
    assert_eq!(
        gain(&fresh.controls).automation.as_ref().unwrap().points,
        [(0., -6.), (2., -6.), (4., -18.), (6., -18.)]
    );
}

#[test]
fn quantized_restart_preserves_initial_value_and_the_original_slope() {
    let doc = load(&range(
        &curve_xml("0.250"),
        "<renderStartTime>2.18</renderStartTime>",
    ));
    let plan = doc.to_realtime_engine_plan().unwrap();
    let control = gain(&plan.controls);
    let first = &control.automation.as_ref().unwrap().points;
    assert_eq!(first[0], (0., control.value));
    assert_eq!(first[1].0, 0.);
    assert!((first[1].1 - -7.08).abs() < 1e-12);
    assert!((first[2].0 - 1.82).abs() < 1e-12);
    assert_eq!(first[2].1, -18.);
    let raw_midpoint = (first[1].1 + first[2].1) / 2.;
    assert!((raw_midpoint - -12.54).abs() < 1e-12);
    assert_ne!(first[0].1, first[1].1);
}

#[test]
fn fixed_pass_distinguishes_seeded_finished_and_manual_controls() {
    for (xml, value, manual_locked) in [
        (GAIN.to_owned(), -6., false),
        (
            automate(r#"<linePoint x="0" y="-9"/>"#, "-1", "LINEAR"),
            -9.,
            true,
        ),
        (
            range(&curve_xml("-1"), "<renderStartTime>6</renderStartTime>"),
            -18.,
            true,
        ),
    ] {
        let doc = load(&xml);
        let direct = doc.to_realtime_engine_plan().unwrap();
        let hosted = doc
            .compile_playback_with_host(false, &HashMap::new(), CsdOptions::default(), &mut |_| {
                panic!("Unexpected host request")
            })
            .unwrap();
        for plan in [direct, hosted] {
            let control = gain(&plan.controls);
            assert_eq!(control.value, value);
            assert_eq!(control.manual_locked, manual_locked);
            assert!(control.automation.is_none());
        }
    }
}

#[test]
fn tempo_steps_split_continuous_segments_and_preserve_same_beat_order() {
    let xml = automate(
        r#"<linePoint x="0" y="-6"/><linePoint x="4" y="-18"/><linePoint x="4" y="-12"/><linePoint x="6" y="-12"/>"#,
        "-1",
        "LINEAR",
    );
    let xml = range(
        &map(
            &xml,
            r#"<tempoPoint beat="0" tempo="60" curve="CONSTANT"/>
                     <tempoPoint beat="2" tempo="120"/>"#,
        ),
        "<renderStartTime>1</renderStartTime><renderEndTime>3</renderEndTime>",
    );
    let doc = load(&xml);
    let plan = doc.to_realtime_engine_plan().unwrap();
    assert!(
        plan.playback
            .csd_text
            .contains("t 0 60.0 1.0 60.0 1.0 120.0")
    );
    let points = &gain(&plan.controls).automation.as_ref().unwrap().points;
    assert_eq!(points, &[(0., -9.), (1., -12.), (2., -18.)]);
    for (elapsed, value) in [(0.5, -10.5), (1.25, -13.5)] {
        let run = points.partition_point(|p| p.0 <= elapsed);
        let (x, y) = points[run - 1];
        let (end, next) = points[run];
        assert_eq!(y + (next - y) / (end - x) * (elapsed - x), value);
        assert_eq!(
            plan.playhead(elapsed),
            doc.transport().unwrap().playhead(elapsed)
        );
    }

    let reopened = load(&xml.replace("<renderEndTime>3</renderEndTime>", ""));
    let plan = reopened.to_realtime_engine_plan().unwrap();
    assert_eq!(
        gain(&plan.controls).automation.as_ref().unwrap().points,
        [(0., -9.), (1., -12.), (2., -18.), (2., -12.), (3., -12.)]
    );
}

#[test]
fn ramp_clocks_support_step_curves_and_refuse_changing_continuous_curves() {
    let timing = r#"<tempoPoint beat="0" tempo="60" curve="LINEAR"/>
                    <tempoPoint beat="4" tempo="120"/>"#;
    let xml = range(&map(&curve_xml("-1"), timing), RANGE);
    let continuous = load(&xml);
    assert!(continuous.to_realtime_playback_csd().is_ok());
    assert!(
        continuous
            .to_realtime_engine_plan()
            .unwrap_err()
            .message
            .contains("tempo ramp")
    );

    let step = load(
        &xml.replace(r#"curve="LINEAR""#, r#"curve="STEP""#)
            .replace(r#"tempo="60" curve="STEP""#, r#"tempo="60" curve="LINEAR""#),
    );
    let plan = step.to_realtime_engine_plan().unwrap();
    let automation = gain(&plan.controls).automation.as_ref().unwrap();
    assert_eq!(automation.curve, EngineCurve::Step);
    assert_eq!(automation.points[0], (0., -6.));
    // Through the cut, integrate the original ramp's seconds per beat.
    let elapsed = 0.15234375;
    assert!((plan.playhead(elapsed) - 3.25).abs() < 1e-12);
    assert!((plan.playhead(elapsed) - step.transport().unwrap().playhead(elapsed)).abs() < 1e-12);
    assert!(automation.points[1].0 > elapsed);
}

#[test]
fn authored_tempo_is_relative_and_conflicting_or_unqualified_score_clocks_fail() {
    let xml = range(&curve_xml("-1"), RANGE);
    let doc = load(&global(&xml, "t 0 120"));
    let plan = doc.to_realtime_engine_plan().unwrap();
    assert_eq!(
        gain(&plan.controls).automation.as_ref().unwrap().points,
        [(0., -12.), (0.5, -18.)]
    );
    assert_eq!(plan.playhead(0.125), 3.25);
    assert_eq!(
        plan.playhead(0.125),
        doc.transport().unwrap().playhead(0.125)
    );

    let conflict = map(
        &global(&xml, "t 0 120"),
        r#"<tempoPoint beat="0" tempo="60"/>"#,
    );
    let doc = load(&conflict);
    assert!(doc.to_realtime_playback_csd().is_ok());
    assert!(
        doc.to_realtime_engine_plan()
            .unwrap_err()
            .message
            .contains("competes")
    );

    for score in [
        "t 1 120",
        "t 0 60\nt 0 120",
        "; this is outside the standalone form\nt 0 120",
        "s",
        "#define RATE #120#\nt 0 $RATE",
    ] {
        let doc = load(&global(&xml, score));
        assert!(doc.to_realtime_engine_plan().is_err(), "{score}");
    }
}

#[test]
fn compact_tempo_drives_the_excerpt_clock_without_changing_project_time_or_text() {
    let xml = global(&range(GAIN, RANGE), "t0 132");
    let doc = load(&xml);
    let saved = doc.project().unwrap().save_xml();
    assert!(saved.contains("<globalSco>t0 132</globalSco>"));
    for doc in [doc, load(&saved)] {
        let transport = doc.transport().unwrap();
        let plan = doc.to_realtime_engine_plan().unwrap();
        assert_eq!(transport.project_seconds_at(1.), 1.);
        assert!((plan.playhead(0.125) - 3.275).abs() < 1e-12);
        assert_eq!(plan.playhead(0.125), transport.playhead(0.125));
        for csd in [
            doc.to_csd().unwrap(),
            doc.to_disk_csd().unwrap(),
            plan.playback.csd_text,
        ] {
            assert_eq!(csd.lines().filter(|line| *line == "t0 132").count(), 1);
        }
        assert_eq!(doc.project().unwrap().save_xml(), saved);
    }
}

#[test]
fn compact_tempo_ramp_integrates_beat_duration_from_the_excerpt_start() {
    let doc = load(&global(&range(GAIN, RANGE), "t0 60 0.5 120"));
    let plan = doc.to_realtime_engine_plan().unwrap();
    let transport = doc.transport().unwrap();
    // Seconds per beat decrease linearly from 1 to 0.5 over half a beat.
    for (elapsed, beat) in [(0.21875, 3.25), (0.375, 3.5)] {
        assert!((plan.playhead(elapsed) - beat).abs() < 1e-12);
        assert_eq!(plan.playhead(elapsed), transport.playhead(elapsed));
    }
}

#[test]
fn compact_tempo_steps_split_automation_and_ramps_reject_changing_linear_segments() {
    let xml = range(&curve_xml("-1"), RANGE);
    let doc = load(&global(&xml, "t0 60 0.25 60 0.25 120"));
    let plan = doc.to_realtime_engine_plan().unwrap();
    assert_eq!(
        gain(&plan.controls).automation.as_ref().unwrap().points,
        [(0., -12.), (0.25, -13.5), (0.625, -18.)]
    );
    assert_eq!(plan.playhead(0.375), 3.5);
    assert_eq!(
        plan.playhead(0.375),
        doc.transport().unwrap().playhead(0.375)
    );
    let ramp = load(&global(&xml, "t0 60 1 120"));
    assert!(
        ramp.to_realtime_engine_plan()
            .unwrap_err()
            .message
            .contains("tempo ramp")
    );
}

#[test]
fn compact_tempo_cannot_mask_bad_fields_or_a_competing_map() {
    let conflict = map(
        &global(GAIN, "t0 132"),
        r#"<tempoPoint beat="0" tempo="60"/>"#,
    );
    let doc = load(&conflict);
    assert!(
        doc.to_realtime_playback_csd()
            .unwrap()
            .csd_text
            .contains("t0 132\nt 0 60.0")
    );
    assert!(
        doc.to_realtime_engine_plan()
            .unwrap_err()
            .message
            .contains("competes")
    );

    for score in [
        "tempo 132",
        "t0 60 .5 120",
        "t0 60 0.5 +120",
        "t0 +132",
        "t+0 132",
        "t.0 132",
        "t-0 132",
        "t1 132",
        "t0",
        "t0 120 1",
        "t0 0",
        "t0 -120",
        "t0 NaN",
        "t0 1e999",
        "t0 1e-310",
        "t0 60 3 120 2 90",
        "t0 60\nt0 120",
        "t0 60\ni1 0 1",
    ] {
        let doc = load(&global(GAIN, score));
        let saved = doc.project().unwrap().save_xml();
        assert!(doc.to_realtime_engine_plan().is_err(), "{score}");
        assert_eq!(doc.project().unwrap().save_xml(), saved);
    }
}

#[test]
fn duplicate_authored_id_and_bad_reload_cannot_publish_a_plan() {
    let instrument = r#"<instrumentAssignment arrangementId="2">
        <instrument type="blue.orchestra.BlueSynthBuilder">
          <name>Controls</name>
          <parameterList><parameter name="gain" uniqueId="study-gain" value="0.4" bdresolution="0.10"/></parameterList>
          <graphicInterface>
            <bsbObject type="blue.orchestra.blueSynthBuilder.BSBGroup">
              <bsbObject type="blue.orchestra.blueSynthBuilder.BSBHSlider" uniqueId="control" version="2">
                <objectName>gain</objectName><minimum>0</minimum><maximum>1</maximum><value>0.4</value>
                <bdresolution>0.10</bdresolution><automationAllowed>true</automationAllowed>
              </bsbObject>
            </bsbObject>
          </graphicInterface>
        </instrument>
      </instrumentAssignment>"#;
    let duplicate = GAIN.replace("</arrangement>", &format!("{instrument}</arrangement>"));
    let doc = load(&duplicate);
    assert!(doc.to_realtime_playback_csd().is_ok());
    let matches = doc
        .automation_snapshot()
        .parameters
        .into_iter()
        .filter(|parameter| parameter.id == "study-gain")
        .collect::<Vec<_>>();
    assert_eq!(matches.len(), 2);
    assert_ne!(matches[0].owner, matches[1].owner);
    let error = doc.to_realtime_engine_plan().unwrap_err();
    assert!(error.message.contains("study-gain"), "{error}");
    assert!(
        error.message.contains("no unique authored owner"),
        "{error}"
    );

    let mut doc = load(GAIN);
    assert!(!doc.load_xml("<bad>", "bad.blue", "failed").ok);
    assert!(
        doc.to_realtime_engine_plan()
            .unwrap_err()
            .message
            .contains("load failed")
    );
    assert!(
        !doc.load_xml(&curve_xml("1E-16"), "bad-resolution.blue", "failed")
            .ok
    );
}

#[test]
fn a_late_first_point_never_extrapolates_a_gain_spike() {
    let xml = automate(
        r#"<linePoint x="1" y="-6"/><linePoint x="2" y="-96"/>"#,
        "-1",
        "LINEAR",
    );
    let plan = load(&xml).to_realtime_engine_plan().unwrap();
    assert_eq!(
        gain(&plan.controls).automation.as_ref().unwrap().points,
        [(0., -6.), (1., -6.), (2., -96.)]
    );
}

#[test]
fn machine_private_controls_bind_the_prepared_pass_and_stay_out_of_live_writes() {
    use blue_data::project::LiveControlError;

    let machine = |start, enabled| {
        format!(
            r#"<soundObject type="Machine">
      <startTime>{start}</startTime><subjectiveDuration>2</subjectiveDuration><timeBehavior>2</timeBehavior>
      <outputMode>AUDIO</outputMode>
      <instrument type="blue.orchestra.BlueSynthBuilder"><name>Private</name>
        <instrumentText>kGain = &lt;gain&gt;</instrumentText>
        <graphicInterface><bsbObject type="blue.orchestra.blueSynthBuilder.BSBGroup">
          <bsbObject type="blue.orchestra.blueSynthBuilder.BSBHSlider" uniqueId="slider">
            <objectName>gain</objectName><automationAllowed>true</automationAllowed><value>0.25</value>
          </bsbObject>
        </bsbObject></graphicInterface>
        <parameterList><parameter uniqueId="same" name="gain" min="0" max="1" value="0.25" bdresolution="0.2500" automationEnabled="{enabled}">
          <line min="0" max="1" version="2"><linePoint x="0" y="0"/><linePoint x="1" y="1"/></line>
        </parameter></parameterList>
      </instrument>
      <scoreGeneration mode="CSOUND_SCORE" languageType="JAVASCRIPT"><code/><noteText/><commandLine/></scoreGeneration><comment/>
    </soundObject>"#
        )
    };
    let baseline = load(GAIN);
    let public_count = baseline
        .to_realtime_playback_csd()
        .unwrap()
        .parameters
        .len();
    let collision = format!("private:{public_count}");
    let delayed = machine(1, true);
    let linear = delayed.replace(r#"bdresolution="0.2500""#, r#"bdresolution="-1""#);
    let xml = GAIN.replace("study-gain", &collision).replace(
        r#"<soundLayer name="Layer 2"/>"#,
        &format!(
            r#"<soundLayer name="Layer 2">{}{}</soundLayer>"#,
            linear,
            machine(4, false),
        ),
    );
    let doc = load(&xml);
    let playback = doc.to_realtime_playback_csd().unwrap();
    let plan = doc.to_realtime_engine_plan().unwrap();
    let catalog = doc.automation_snapshot();
    assert_eq!(
        catalog.parameters.len(),
        baseline.automation_snapshot().parameters.len()
    );
    assert_eq!(
        serde_json::to_value(&plan.playback).unwrap(),
        serde_json::to_value(&playback).unwrap(),
    );
    let (public, private) = plan.controls.split_at(public_count);
    let public = public
        .iter()
        .find(|control| control.parameter_id == collision)
        .unwrap();
    let [automated, fixed] = private else {
        panic!("two generated controls");
    };
    assert_eq!(automated.parameter_id, format!("{collision}_"));
    assert_eq!(fixed.parameter_id, format!("private:{}", public_count + 1));
    for control in [automated, fixed] {
        assert_eq!((control.min, control.max), (0., 1.));
        assert_eq!(control.policy, EngineControlPolicy::NextNote);
        // A placement's channel follows its own knob once no curve holds it.
        assert_eq!(
            control.manual_locked,
            control.parameter_id == format!("{collision}_")
        );
        assert!(matches!(
            plan.manual_preview(&doc, &control.owner, &control.parameter_id, 0.5),
            Err(LiveControlError::Unsupported),
        ));
    }
    assert_eq!(automated.resolution, "-1");
    assert_eq!(fixed.resolution, "0.2500");
    let points = &automated.automation.as_ref().unwrap().points;
    assert!(
        points
            .iter()
            .any(|&(time, value)| time == 3. && value == 1.)
    );
    assert_eq!(fixed.value, 0.25);
    assert!(fixed.automation.is_none());

    let live = plan.live_state(&doc).unwrap();
    assert!(live.requires_ordinary_writer());
    let fader = live
        .manual_preview(&public.owner, &public.parameter_id, -12.)
        .unwrap();
    let repeated = plan.restage(&[fader], None).unwrap();
    let repeated_public = repeated
        .controls
        .iter()
        .find(|control| control.parameter_id == collision)
        .unwrap();
    assert_eq!(repeated_public.value, -12.);
    assert_eq!(&repeated.controls[public_count..], private);

    let quantized = load(&xml.replace(&linear, &machine(0, true)))
        .to_realtime_engine_plan()
        .unwrap();
    assert_eq!(quantized.controls[public_count].resolution, "0.2500");
    assert!(quantized.controls[public_count].automation.is_some());
    // A quantized curve that begins later holds its first value until then.
    let later = load(&xml.replace(&linear, &delayed))
        .to_realtime_engine_plan()
        .unwrap();
    let control = &later.controls[public_count];
    let points = &control.automation.as_ref().unwrap().points;
    assert_eq!(points[0], (0., control.value));
    assert!(
        points[1].0 > 0. && points[1].1 == control.value,
        "{points:?}"
    );
}

/// Electron seeds time zero with the value at the render start, so a line
/// that begins later is playable, quantized or not.
#[test]
fn a_quantized_line_may_begin_after_the_render_start() {
    let xml = automate(
        r#"<linePoint x="1" y="-6"/><linePoint x="2" y="-6"/><linePoint x="4" y="-18"/>"#,
        "0.250",
        "LINEAR",
    );
    let plan = load(&xml).to_realtime_engine_plan().unwrap();
    let control = gain(&plan.controls);
    let points = &control.automation.as_ref().unwrap().points;
    assert_eq!(points[..2], [(0., control.value), (1., -6.)]);
}

/// Between time zero and its first point a line extends its first segment
/// backwards. A later render start takes that value and ramps to the point, as
/// Electron does.
#[test]
fn a_quantized_line_ramps_from_its_extrapolated_start() {
    let xml = automate(
        r#"<linePoint x="1" y="-8"/><linePoint x="2" y="-10"/>"#,
        "0.250",
        "LINEAR",
    );
    let xml = range(&xml, "<renderStartTime>0.5</renderStartTime>");
    let plan = load(&xml).to_realtime_engine_plan().unwrap();
    let control = gain(&plan.controls);
    assert!(
        control.value > -7.25 && control.value < -6.5,
        "{}",
        control.value
    );
    let points = &control.automation.as_ref().unwrap().points;
    assert_eq!(points, &[(0., control.value), (0.5, -8.), (1.5, -10.)]);
}

fn bsb_param_xml(min: &str, max: &str, value: &str, enabled: &str, points: &str) -> String {
    let instrument = format!(
        r#"<instrumentAssignment arrangementId="2">
        <instrument type="blue.orchestra.BlueSynthBuilder">
          <name>OutOfBounds</name>
          <instrumentText>kGain = &lt;gain&gt;</instrumentText>
          <parameterList><parameter name="gain" uniqueId="oob-gain" min="{min}" max="{max}" value="{value}" bdresolution="-1" automationEnabled="{enabled}">
            <line min="{min}" max="{max}" version="2">{points}</line>
          </parameter></parameterList>
          <graphicInterface>
            <bsbObject type="blue.orchestra.blueSynthBuilder.BSBGroup">
              <bsbObject type="blue.orchestra.blueSynthBuilder.BSBHSlider" uniqueId="oob-slider" version="2">
                <objectName>gain</objectName><minimum>{min}</minimum><maximum>{max}</maximum><value>{value}</value>
                <bdresolution>-1</bdresolution><automationAllowed>true</automationAllowed>
              </bsbObject>
            </bsbObject>
          </graphicInterface>
        </instrument>
      </instrumentAssignment>"#
    );
    GAIN.replace("</arrangement>", &format!("{instrument}</arrangement>"))
}

#[test]
fn non_automated_parameter_allows_historical_out_of_bounds_fixed_seed() {
    let xml = bsb_param_xml(
        "0",
        "1",
        "7.3536",
        "false",
        r#"<linePoint x="0.0" y="7.3536"/>"#,
    );
    let doc = load(&xml);

    let plan = doc.to_realtime_engine_plan().unwrap();
    let control = plan
        .controls
        .iter()
        .find(|control| control.parameter_id == "oob-gain")
        .unwrap();
    assert_eq!((control.min, control.max), (0.0, 1.0));
    assert_eq!(control.value, 7.3536);
    assert!(control.automation.is_none());

    let (_score, live_plan) = doc.prepare_live_input_plan().unwrap();
    let live_control = live_plan
        .controls
        .iter()
        .find(|control| control.parameter_id == "oob-gain")
        .unwrap();
    assert_eq!((live_control.min, live_control.max), (0.0, 1.0));
    assert_eq!(live_control.value, 7.3536);
    assert!(live_control.automation.is_none());
}
