use blue_data::project::ProjectDocument;

const SINE: &str = include_str!("../../../fixtures/sine.blue");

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
    let always = machine("0").replace(
        "</instrument>",
        "<alwaysOnInstrumentText>kA = 1</alwaysOnInstrumentText></instrument>",
    );
    for (voice, reason) in [(poly, "untransformed"), (always, "always-on")] {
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

fn edit(
    doc: &mut ProjectDocument,
    target: &str,
    edit: blue_data::project::MachineEdit,
) -> Result<Option<blue_data::project::ProjectChange>, blue_data::project::EditError> {
    use blue_data::project::{ProjectOperation, SoundObjectEdit};
    doc.submit(ProjectOperation::SoundObject(doc.sound_object_patch(
        target.into(),
        SoundObjectEdit::Machine { edit },
    )))
}

fn targets(doc: &ProjectDocument) -> Vec<String> {
    use blue_data::project::ObjectPropertiesKind;
    doc.object_properties_targets()
        .into_iter()
        .filter(|target| target.kind == ObjectPropertiesKind::Machine)
        .map(|target| target.id)
        .collect()
}

#[test]
fn audio_machine_keeps_inactive_timing_until_score_output_is_enabled() {
    use blue_data::project::{MachineEdit, MachineOutput, TimeBehavior};

    let plain = load(&layer(&machine("0"))).to_disk_csd().unwrap();
    let save = |doc: &ProjectDocument| doc.project().unwrap().checked_save_xml().unwrap();
    for (raw, output) in [
        ("-1", MachineOutput::Score),
        ("NOT_SUPPORTED", MachineOutput::Both),
    ] {
        let xml = layer(&machine("0")).replace(
            "<outputMode>",
            &format!(
                "<timeBehavior>{raw}</timeBehavior><repeatPoint>1.25</repeatPoint><outputMode>"
            ),
        );
        let mut doc = load(&xml);
        let before = save(&doc);
        assert!(before.contains("<timeBehavior>-1</timeBehavior>"));
        assert_eq!(save(&load(&before)), before);
        assert_eq!(doc.to_disk_csd().unwrap(), plain);
        assert_eq!(
            doc.to_csd().unwrap(),
            load(&layer(&machine("0"))).to_csd().unwrap()
        );
        let key = targets(&doc).remove(0);
        let timing = doc.object_properties(&key).unwrap();
        assert_eq!(timing.time_behavior, TimeBehavior::NotSupported);
        assert_eq!(timing.repeat_point.unwrap().beats, 1.25);
        let sound = doc.machine_sound(&key).unwrap();
        let configure = |output| MachineEdit::SetConfiguration {
            output,
            score_mode: sound.score_mode,
            language: sound.language,
            edit_enabled: sound.edit_enabled,
        };
        assert!(
            edit(&mut doc, &key, configure(MachineOutput::Audio))
                .unwrap()
                .is_none()
        );
        let mut reserved = load(&xml.replace(">gain</objectName>", ">MACHINE_ID</objectName>"));
        let reserved_key = targets(&reserved).remove(0);
        let snapshot = save(&reserved);
        let revision = reserved.revision();
        assert_eq!(
            edit(&mut reserved, &reserved_key, configure(MachineOutput::Both)).unwrap_err(),
            blue_data::project::EditError::ReservedMachineControl
        );
        assert_eq!(save(&reserved), snapshot);
        assert_eq!(reserved.revision(), revision);

        let change = edit(&mut doc, &key, configure(output)).unwrap().unwrap();
        let after = save(&doc);
        let active = doc.object_properties(&key).unwrap();
        assert_eq!(active.time_behavior, TimeBehavior::Scale);
        assert_eq!(active.repeat_point, timing.repeat_point);
        assert_eq!(save(&load(&after)), after);
        let redo = doc.replay(&change.inverse).unwrap();
        assert_eq!(save(&doc), before);
        assert_eq!(doc.object_properties(&key).unwrap(), timing);
        doc.replay(&redo.inverse).unwrap();
        assert_eq!(save(&doc), after);

        assert_eq!(targets(&doc), [key]);

        // Direct active sentinels still lack a safe score transform.
        let bad = xml.replace(
            ">AUDIO<",
            if output == MachineOutput::Both {
                ">BOTH<"
            } else {
                ">SCORE<"
            },
        );
        let revision = doc.revision();
        let failure = doc.load_xml(&bad, "active.blue", "active");
        assert!(!failure.ok);
        assert!(
            failure
                .diagnostics
                .last()
                .unwrap()
                .issue
                .path
                .ends_with("/timeBehavior[1]")
        );
        assert_eq!(doc.revision(), revision);
        assert_eq!(save(&doc), after);
    }
}

#[test]
fn activating_a_machine_preserves_an_authored_repeat_and_its_events() {
    use blue_data::project::{MachineEdit, MachineOutput, TimeBehavior};

    let voice = machine("0")
        .replace(
            "<outputMode>",
            "<timeBehavior>3</timeBehavior><repeatPoint>1.25</repeatPoint><outputMode>",
        )
        .replace("<noteText/>", "<noteText>i1 0 0.5 337 0.05</noteText>");
    let mut doc = load(&layer(&voice));
    let key = targets(&doc).remove(0);
    let initial = doc.object_properties(&key).unwrap();
    assert_eq!(initial.time_behavior, TimeBehavior::Repeat);
    let sound = doc.machine_sound(&key).unwrap();
    let change = edit(
        &mut doc,
        &key,
        MachineEdit::SetConfiguration {
            output: MachineOutput::Score,
            score_mode: sound.score_mode,
            language: sound.language,
            edit_enabled: sound.edit_enabled,
        },
    )
    .unwrap()
    .unwrap();
    let score = doc.to_disk_csd().unwrap();
    assert_eq!(score.matches("\t337\t0.05").count(), 2);
    assert_eq!(doc.object_properties(&key).unwrap(), initial);
    let redo = doc.replay(&change.inverse).unwrap();
    assert_eq!(doc.object_properties(&key).unwrap(), initial);
    assert_eq!(
        doc.machine_sound(&key).unwrap().output,
        MachineOutput::Audio
    );
    doc.replay(&redo.inverse).unwrap();
    assert_eq!(doc.to_disk_csd().unwrap(), score);
    assert_eq!(doc.object_properties(&key).unwrap(), initial);
}

#[test]
fn editable_private_lanes_keep_same_ids_isolated_across_csd_history_and_reload() {
    use blue_data::project::{ChangeKind, EditError, MachineEdit, ScoreLinePoint};

    let mut doc = load(&layer(&(machine("0") + &machine("1"))));
    let keys = targets(&doc);
    let first = &keys[0];
    let second = &keys[1];
    let original = doc.machine_sound(first).unwrap();
    let original_second = doc.machine_sound(second).unwrap();
    assert_eq!(original.parameters[0].id, original_second.parameters[0].id);
    assert!(!original.parameters[0].value_editable);
    let before = doc.to_realtime_playback_csd().unwrap();
    let disk_before = doc.to_disk_csd().unwrap();
    let baseline = doc.history_state();
    let revision = doc.revision();
    assert_eq!(
        edit(
            &mut doc,
            first,
            MachineEdit::SetParameterValue {
                parameter: "same".into(),
                value: 0.75
            }
        )
        .unwrap_err(),
        EditError::BsbAutomation
    );
    let edited = MachineEdit::SetAutomation {
        parameter: "same".into(),
        enabled: true,
        curve: "STEP".into(),
        resolution: "0.10".into(),
        points: vec![
            ScoreLinePoint { x: 0., y: 0. },
            ScoreLinePoint { x: 0.5, y: 0.25 },
            ScoreLinePoint { x: 1., y: 0. },
        ],
    };
    let change = edit(&mut doc, first, edited.clone()).unwrap().unwrap();
    assert_eq!(change.kind, ChangeKind::SoundObject);
    assert_eq!(doc.revision(), revision + 1);
    assert_eq!(doc.machine_sound(second).unwrap(), original_second);
    let sound = doc.machine_sound(first).unwrap();
    assert_eq!(sound.parameters[0].curve, "STEP");
    assert_eq!(sound.parameters[0].resolution, "0.10");
    assert_eq!(sound.parameters[0].points[1].y, 0.2);
    let after = doc.to_realtime_playback_csd().unwrap();
    assert_eq!(after.parameters[0].points, [(0., 0.), (1., 0.2), (2., 0.)]);
    assert_eq!(after.parameters[1].points, before.parameters[1].points);
    assert_eq!(
        after.parameters[1].unique_id,
        before.parameters[1].unique_id
    );
    assert_ne!(doc.to_disk_csd().unwrap(), disk_before);
    assert!(edit(&mut doc, first, edited).unwrap().is_none());

    let saved = doc.project().unwrap().checked_save_xml().unwrap();
    let undo = doc.replay(&change.inverse).unwrap();
    assert_eq!(doc.history_state(), baseline);
    assert_eq!(doc.machine_sound(first).unwrap(), original);
    assert_eq!(
        doc.to_realtime_playback_csd().unwrap().csd_text,
        before.csd_text
    );
    let rejected = MachineEdit::SetAutomation {
        parameter: "same".into(),
        enabled: true,
        curve: "LINEAR".into(),
        resolution: "-1".into(),
        points: vec![ScoreLinePoint { x: 1.5, y: 0.4 }],
    };
    let unchanged = doc.revision();
    assert_eq!(
        edit(&mut doc, first, rejected).unwrap_err(),
        EditError::InvalidMachineAutomation
    );
    assert_eq!(doc.revision(), unchanged);
    doc.replay(&undo.inverse).unwrap();
    assert_eq!(doc.project().unwrap().checked_save_xml().unwrap(), saved);

    let reopened = load(&saved);
    let reopened_keys = targets(&reopened);
    assert_eq!(reopened.machine_sound(&reopened_keys[0]).unwrap(), sound);
    assert_eq!(
        reopened.machine_sound(&reopened_keys[1]).unwrap(),
        original_second
    );
}

#[test]
fn changing_only_the_automation_resolution_snaps_the_retained_points() {
    use blue_data::project::MachineEdit;

    let voice = machine("0").replace(
        r#"<linePoint x="0.5" y="1"/>"#,
        r#"<linePoint x="0.5" y="0.25"/>"#,
    );
    let mut doc = load(&layer(&voice));
    let key = &targets(&doc)[0];
    let original = doc.machine_sound(key).unwrap();
    let lane = &original.parameters[0];
    let operation = MachineEdit::SetAutomation {
        parameter: lane.id.clone(),
        enabled: lane.enabled,
        curve: lane.curve.clone(),
        resolution: "0.10".into(),
        points: lane.points.clone(),
    };
    let change = edit(&mut doc, key, operation.clone()).unwrap().unwrap();
    let snapped = doc.machine_sound(key).unwrap();
    assert_eq!(snapped.parameters[0].points[1].y, 0.2);
    let revision = doc.revision();
    assert!(edit(&mut doc, key, operation).unwrap().is_none());
    assert_eq!(doc.revision(), revision);
    let saved = doc.project().unwrap().checked_save_xml().unwrap();
    let reopened = load(&saved);
    assert_eq!(
        reopened.machine_sound(&targets(&reopened)[0]).unwrap(),
        snapped
    );
    let undone = doc.replay(&change.inverse).unwrap();
    assert_eq!(doc.machine_sound(key).unwrap(), original);
    doc.replay(&undone.inverse).unwrap();
    assert_eq!(doc.machine_sound(key).unwrap(), snapped);
}

#[test]
fn enabling_a_short_private_lane_initializes_its_endpoints_and_is_reversible() {
    use blue_data::project::{MachineEdit, ScoreLinePoint};

    let points = r#"<linePoint x="0" y="0"/><linePoint x="0.5" y="1"/><linePoint x="1" y="0"/>"#;
    for (short, expected) in [
        ("", [(0., 1.), (1., 1.)]),
        (
            r#"<linePoint x="0.25" y="0.75"/>"#,
            [(0.25, 0.75), (1., 0.75)],
        ),
        (r#"<linePoint x="1" y="0.75"/>"#, [(0., 0.75), (1., 0.75)]),
    ] {
        let voice = machine("0").replace(points, short).replace(
            r#"value="0.25" automationEnabled="true""#,
            r#"value="1.5" automationEnabled="false""#,
        );
        let mut doc = load(&layer(&voice));
        let key = &targets(&doc)[0];
        let original = doc.machine_sound(key).unwrap();
        let lane = &original.parameters[0];
        let operation = MachineEdit::SetAutomation {
            parameter: lane.id.clone(),
            enabled: true,
            curve: lane.curve.clone(),
            resolution: lane.resolution.clone(),
            points: lane.points.clone(),
        };
        let change = edit(&mut doc, key, operation).unwrap().unwrap();
        let seeded = doc.machine_sound(key).unwrap();
        assert!(seeded.parameters[0].enabled);
        assert_eq!(seeded.parameters[0].value, lane.value);
        assert_eq!(
            seeded.parameters[0].points,
            expected.map(|(x, y)| ScoreLinePoint { x, y })
        );
        let undone = doc.replay(&change.inverse).unwrap();
        assert_eq!(doc.machine_sound(key).unwrap(), original);
        doc.replay(&undone.inverse).unwrap();
        assert_eq!(doc.machine_sound(key).unwrap(), seeded);
    }
}

#[test]
fn editing_one_xy_axis_does_not_overwrite_the_other_manual_parameter() {
    use blue_data::project::{EditError, MachineEdit};

    let voice = machine("0")
        .replace("BSBHSlider", "BSBXYController")
        .replace(r#"uniqueId="slider""#, r#"uniqueId="pad" version="2""#)
        .replace("<value>0.25</value>", "<xValue>0.25</xValue><yValue>0.5</yValue>")
        .replace(r#"name="gain""#, r#"name="gainX""#)
        .replace(r#"automationEnabled="true""#, r#"automationEnabled="false""#)
        .replace(
            "</parameterList>",
            r#"<parameter uniqueId="other" name="gainY" min="0" max="1" value="0.75" automationEnabled="false"/></parameterList>"#,
        );
    let mut doc = load(&layer(&voice));
    let key = &targets(&doc)[0];
    let original = doc.machine_sound(key).unwrap();
    assert!(!original.parameters[0].value_editable);
    assert!(original.parameters[1].value_editable);
    let operation = MachineEdit::SetParameterValue {
        parameter: "same".into(),
        value: 0.8,
    };
    let revision = doc.revision();
    assert_eq!(
        edit(&mut doc, key, operation.clone()).unwrap_err(),
        EditError::InvalidMachineParameter
    );
    assert_eq!(doc.revision(), revision);
    assert_eq!(doc.machine_sound(key).unwrap(), original);

    edit(
        &mut doc,
        key,
        MachineEdit::SetParameterValue {
            parameter: "other".into(),
            value: 0.6,
        },
    )
    .unwrap()
    .unwrap();
    assert!(doc.machine_sound(key).unwrap().parameters[0].value_editable);
    let changed = edit(&mut doc, key, operation).unwrap().unwrap();
    let sound = doc.machine_sound(key).unwrap();
    assert_eq!(sound.parameters[0].value, 0.8);
    assert_eq!(sound.parameters[1].value, 0.6);
    doc.replay(&changed.inverse).unwrap();
    assert_eq!(doc.machine_sound(key).unwrap().parameters[1].value, 0.6);
}

#[test]
fn machine_settings_preserve_inactive_buffers_and_manual_widgets_replay_independently() {
    use blue_data::project::{
        EditError, MachineEdit, MachineLanguage, MachineOutput, MachineScoreMode,
        MachineTextChange, MachineTextField,
    };
    let mut doc = load(&layer(
        &(machine("0") + &machine("1"))
            .replace("automationEnabled=\"true\"", "automationEnabled=\"false\""),
    ));
    let keys = targets(&doc);
    let first = &keys[0];
    let second = doc.machine_sound(&keys[1]).unwrap();
    let old_xml = doc.project().unwrap().checked_save_xml().unwrap();
    let changed = edit(
        &mut doc,
        first,
        MachineEdit::SetParameterValue {
            parameter: "same".into(),
            value: 0.75,
        },
    )
    .unwrap()
    .unwrap();
    assert_eq!(doc.machine_sound(first).unwrap().parameters[0].value, 0.8);
    assert_eq!(doc.machine_sound(&keys[1]).unwrap(), second);
    let redo = doc.replay(&changed.inverse).unwrap();
    assert_eq!(doc.project().unwrap().checked_save_xml().unwrap(), old_xml);
    doc.replay(&redo.inverse).unwrap();

    let text = |field, value: &str| MachineTextChange {
        field,
        value: value.into(),
    };
    let fields = edit(
        &mut doc,
        first,
        MachineEdit::SetTexts {
            changes: vec![
                text(MachineTextField::Code, "script source"),
                text(MachineTextField::NoteText, "i1 0 1 440 0.05"),
                text(MachineTextField::CommandLine, "optional command"),
                text(MachineTextField::Comment, "separate comment"),
            ],
        },
    )
    .unwrap()
    .unwrap();
    let draft = doc.machine_sound(first).unwrap();
    let scoped = edit(
        &mut doc,
        first,
        MachineEdit::SetConfiguration {
            output: MachineOutput::Score,
            score_mode: MachineScoreMode::CsoundScore,
            language: MachineLanguage::External,
            edit_enabled: false,
        },
    )
    .unwrap()
    .unwrap();
    let sound = doc.machine_sound(first).unwrap();
    assert_eq!(sound.instrument_text, draft.instrument_text);
    assert_eq!(sound.code, "script source");
    assert_eq!(sound.command_line, "optional command");
    assert_eq!(sound.comment, "separate comment");
    assert!(!sound.edit_enabled);
    assert!(doc.to_csd().unwrap().contains("\t440\t0.05"));
    let previous = doc.revision();
    assert_eq!(
        edit(
            &mut doc,
            first,
            MachineEdit::SetTexts {
                changes: vec![
                    text(MachineTextField::Code, "correct"),
                    text(MachineTextField::Comment, "\0"),
                ]
            }
        )
        .unwrap_err(),
        EditError::InvalidProjectText
    );
    assert_eq!(doc.revision(), previous);
    assert_eq!(doc.machine_sound(first).unwrap(), sound);
    doc.replay(&scoped.inverse).unwrap();
    assert_eq!(doc.machine_sound(first).unwrap(), draft);
    doc.replay(&fields.inverse).unwrap();
    assert!(doc.machine_sound(first).unwrap().code.is_empty());
}

#[test]
fn machine_creation_keeps_identity_and_both_refuses_a_reserved_widget() {
    use blue_data::project::{
        EditError, MachineEdit, MachineLanguage, MachineOutput, MachineScoreMode, ProjectOperation,
        StructureEdit,
    };

    let mut doc = load(SINE);
    let layer = doc.keyed_score_timeline()[0].layers[0].key.to_opaque_id();
    let created = doc
        .submit(ProjectOperation::Structure(doc.structure_patch(
            StructureEdit::CreateMachine { layer, start: 1. },
        )))
        .unwrap()
        .unwrap();
    let id = targets(&doc)[0].clone();
    let sound = doc.machine_sound(&id).unwrap();
    assert_eq!(sound.output, MachineOutput::Audio);
    assert_eq!(sound.score_mode, MachineScoreMode::Script);
    assert_eq!(sound.language, MachineLanguage::Python);
    assert_eq!(sound.interface.preset_tree.unwrap().name, "Presets");
    let undo = doc.replay(&created.inverse).unwrap();
    assert!(doc.machine_sound(&id).is_err());
    doc.replay(&undo.inverse).unwrap();
    assert_eq!(targets(&doc), [id]);

    let mut reserved = load(&self::layer(&machine("0").replace(
        "<objectName>gain</objectName>",
        "<objectName>MACHINE_ID</objectName>",
    )));
    let id = targets(&reserved)[0].clone();
    let before = reserved.project().unwrap().checked_save_xml().unwrap();
    assert_eq!(
        edit(
            &mut reserved,
            &id,
            MachineEdit::SetConfiguration {
                output: MachineOutput::Both,
                score_mode: MachineScoreMode::CsoundScore,
                language: MachineLanguage::Python,
                edit_enabled: false,
            }
        )
        .unwrap_err(),
        EditError::ReservedMachineControl
    );
    assert_eq!(
        reserved.project().unwrap().checked_save_xml().unwrap(),
        before
    );
}
#[test]
fn machine_phase_writes_the_last_coincident_point_and_replays_only_one_owner() {
    use blue_data::project::{BsbEdit, MachineEdit};
    let first = machine("2")
        .replace(
            "automationEnabled=",
            r#"bdresolution="0.25" automationEnabled="#,
        )
        .replace(
            r#"<linePoint x="0.5" y="1"/>"#,
            r#"<linePoint x="0.5" y="0.25"/><linePoint x="0.5" y="1"/>"#,
        );
    let mut doc = load(&layer(&(first + &machine("1"))));
    let ids = targets(&doc);
    let target = &ids[0];
    let before = doc.project().unwrap().save_xml();
    let other = doc.machine_sound(&ids[1]).unwrap();
    assert_eq!(doc.machine_timeline_range(target), Some((2., 4.)));
    let gesture = |phase| MachineEdit::Bsb {
        edit: Box::new(BsbEdit::SetValue {
            widget: "slider".into(),
            value: 0.75,
        }),
        phase,
    };
    for phase in [None, Some(f64::NAN), Some(-0.01), Some(1.01)] {
        assert!(edit(&mut doc, target, gesture(phase)).is_err());
        assert_eq!(doc.revision(), 0);
        assert_eq!(doc.project().unwrap().save_xml(), before);
    }
    let change = edit(&mut doc, target, gesture(Some(0.5))).unwrap().unwrap();
    let after = doc.machine_sound(target).unwrap();
    let points = &after.parameters[0].points;
    assert_eq!(points.len(), 4);
    assert_eq!((points[1].y, points[2].y), (0.25, 0.75));
    assert_eq!(after.parameters[0].value, 0.8);
    assert_eq!(doc.machine_sound(&ids[1]).unwrap(), other);
    let revision = doc.revision();
    assert!(
        edit(&mut doc, target, gesture(Some(0.5)))
            .unwrap()
            .is_none()
    );
    assert_eq!(doc.revision(), revision);
    let saved = doc.project().unwrap().checked_save_xml().unwrap();
    let fresh = load(&saved);
    assert_eq!(fresh.machine_sound(&targets(&fresh)[0]).unwrap(), after);
    assert_eq!(fresh.to_disk_csd().unwrap(), doc.to_disk_csd().unwrap());
    let undo = doc.replay(&change.inverse).unwrap();
    assert_eq!(doc.project().unwrap().save_xml(), before);
    doc.replay(&undo.inverse).unwrap();
    assert_eq!(doc.project().unwrap().save_xml(), saved);
    assert_eq!(targets(&doc), ids);
}

#[test]
fn machine_interface_edit_mode_is_independent_and_reversible() {
    use blue_data::project::{MachineEdit, MachineLanguage, MachineOutput, MachineScoreMode};

    let voice = machine("0").replace(
        "type=\"blue.orchestra.BlueSynthBuilder\"",
        "type=\"blue.orchestra.BlueSynthBuilder\" editEnabled=\"false\"",
    );
    let mut doc = load(&layer(&(voice + &machine("3"))));
    let keys = targets(&doc);
    let first = &keys[0];
    let original = doc.machine_sound(first).unwrap();
    let sibling = doc.machine_sound(&keys[1]).unwrap();
    let csd = doc.to_disk_csd().unwrap();
    assert!(original.interface_edit_enabled);
    assert!(!original.edit_enabled);

    let toggle = MachineEdit::SetInterfaceEditEnabled { enabled: false };
    let change = edit(&mut doc, first, toggle.clone()).unwrap().unwrap();
    let edited = doc.machine_sound(first).unwrap();
    assert!(!edited.interface_edit_enabled);
    assert!(!edited.edit_enabled);
    assert_eq!(doc.machine_sound(&keys[1]).unwrap(), sibling);
    assert_eq!(doc.to_disk_csd().unwrap(), csd);
    let revision = doc.revision();
    assert!(edit(&mut doc, first, toggle).unwrap().is_none());
    assert_eq!(doc.revision(), revision);
    let redo = doc.replay(&change.inverse).unwrap();
    assert_eq!(doc.machine_sound(first).unwrap(), original);
    doc.replay(&redo.inverse).unwrap();
    assert_eq!(doc.machine_sound(first).unwrap(), edited);

    edit(
        &mut doc,
        first,
        MachineEdit::SetConfiguration {
            output: MachineOutput::Audio,
            score_mode: MachineScoreMode::CsoundScore,
            language: MachineLanguage::JavaScript,
            edit_enabled: true,
        },
    )
    .unwrap()
    .unwrap();
    let code_editable = doc.machine_sound(first).unwrap();
    assert!(code_editable.edit_enabled);
    assert!(!code_editable.interface_edit_enabled);
    let restored = load(&doc.project().unwrap().checked_save_xml().unwrap());
    let restored_targets = targets(&restored);
    assert_eq!(
        restored.machine_sound(&restored_targets[0]).unwrap(),
        code_editable
    );
    assert_eq!(
        restored.machine_sound(&restored_targets[1]).unwrap(),
        sibling
    );
}

#[test]
fn xy_keyboard_gesture_never_samples_the_opposite_lane() {
    use blue_data::project::{BsbEdit, MachineEdit};
    let voice = machine("0")
        .replace("BSBHSlider", "BSBXYController")
        .replace(r#"uniqueId="slider""#, r#"uniqueId="pad" version="2""#)
        .replace("<value>0.25</value>", "<xValue>0.25</xValue><yValue>0.5</yValue>")
        .replace(r#"name="gain""#, r#"name="gainX""#)
        .replace("&lt;gain&gt;", "&lt;gainX&gt;")
        .replace("</parameterList>", r#"<parameter uniqueId="other" name="gainY" min="0" max="1" value="0.75" automationEnabled="false"/></parameterList>"#);
    let mut doc = load(&layer(&voice));
    let key = &targets(&doc)[0];
    let original = doc.machine_sound(key).unwrap();
    let initial = doc.project().unwrap().save_xml();
    for axis in [
        BsbEdit::SetY {
            widget: "pad".into(),
            value: 1.0,
        },
        BsbEdit::SetX {
            widget: "pad".into(),
            value: 0.9,
        },
    ] {
        let change = edit(
            &mut doc,
            key,
            MachineEdit::Bsb {
                edit: Box::new(axis.clone()),
                phase: Some(0.25),
            },
        )
        .unwrap()
        .unwrap();
        let after = doc.machine_sound(key).unwrap();
        if matches!(axis, BsbEdit::SetY { .. }) {
            assert_eq!(after.parameters[0], original.parameters[0]);
            assert_eq!(after.parameters[1].value, 1.);
        } else {
            assert_eq!(after.parameters[1], original.parameters[1]);
            assert_eq!(after.parameters[0].points.len(), 4);
        }
        let xml = doc.project().unwrap().checked_save_xml().unwrap();
        let reopened = load(&xml);
        assert_eq!(
            reopened.machine_sound(&targets(&reopened)[0]).unwrap(),
            after
        );
        let undo = doc.replay(&change.inverse).unwrap();
        assert_eq!(doc.project().unwrap().save_xml(), initial);
        let redo = doc.replay(&undo.inverse).unwrap();
        assert_eq!(doc.project().unwrap().save_xml(), xml);
        doc.replay(&redo.inverse).unwrap();
    }
}

#[test]
fn machine_automation_refuses_unstable_snaps_without_consuming_redo() {
    use blue_data::project::{BsbEdit, EditError, MachineEdit};

    let voice = machine("0")
        .replace(r#"max="1""#, r#"max="0.98""#)
        .replace(
            r#"value="0.25" automationEnabled"#,
            r#"value="0.25" bdresolution="0.1" automationEnabled"#,
        )
        .replace(
            "<value>0.25",
            "<bdresolution>0.01</bdresolution><value>0.25",
        );
    for phase_edit in [true, false] {
        let mut doc = load(&layer(&voice));
        let key = &targets(&doc)[0];
        let original = doc.machine_sound(key).unwrap();
        let lane = &original.parameters[0];
        let operation = |value| {
            if phase_edit {
                MachineEdit::Bsb {
                    edit: Box::new(BsbEdit::SetValue {
                        widget: "slider".into(),
                        value,
                    }),
                    phase: Some(0.5),
                }
            } else {
                let mut points = lane.points.clone();
                points[1].y = value;
                MachineEdit::SetAutomation {
                    parameter: lane.id.clone(),
                    enabled: true,
                    curve: lane.curve.clone(),
                    resolution: lane.resolution.clone(),
                    points,
                }
            }
        };
        let change = edit(&mut doc, key, operation(0.94)).unwrap().unwrap();
        let after = doc.machine_sound(key).unwrap();
        assert_eq!(after.parameters[0].points[1].y, 0.9);
        let xml = doc.project().unwrap().checked_save_xml().unwrap();
        let reopened = load(&xml);
        assert_eq!(
            reopened.machine_sound(&targets(&reopened)[0]).unwrap(),
            after
        );
        let undo = doc.replay(&change.inverse).unwrap();
        let revision = doc.revision();
        assert_eq!(
            edit(&mut doc, key, operation(0.96)).unwrap_err(),
            EditError::InvalidMachineAutomation
        );
        assert_eq!(doc.revision(), revision);
        assert_eq!(doc.machine_sound(key).unwrap(), original);
        doc.replay(&undo.inverse).unwrap();
        assert_eq!(doc.project().unwrap().checked_save_xml().unwrap(), xml);
    }
}
