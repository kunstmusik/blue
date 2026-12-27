//! The launcher graph admits whole projects and refuses what it cannot play.
use blue_data::project::{
    ArrangementEdit, ClipHost, HostReply, HostRequest, ProjectDocument, ProjectOperation,
};

const PROJECT: &str = include_str!("../../blue-host/tests/fixtures/clips-launcher.blue");

fn load(xml: &str) -> ProjectDocument {
    let mut doc = ProjectDocument::default();
    let result = doc.load_xml(xml, "launcher.blue", "launcher");
    assert!(result.ok, "{result:?}");
    doc
}

fn swap(xml: &str, from: &str, to: &str) -> String {
    assert!(xml.contains(from), "{from}");
    xml.replacen(from, to, 1)
}

/// Replace the object in the "low" bin.
fn low(kind: &str, body: &str) -> String {
    let xml = swap(
        PROJECT,
        "blue.soundObject.GenericScore",
        &format!("blue.soundObject.{kind}"),
    );
    swap(&xml, "<score>i1 0 3.9 220 0.12</score>", body)
}

/// A second instrument with a UDO and a table, a Track instrument, and a
/// mixer with an effect, a Send and a bus.
fn graph() -> String {
    let xml = swap(
        PROJECT,
        "</arrangement>",
        r#"<instrumentAssignment arrangementId="2" isEnabled="true">
      <instrument type="blue.orchestra.GenericInstrument" enabled="true">
        <name>Table</name>
        <instrumentText>aTone oscili p5, p4, 1
aTone = Halve(aTone)
blueMixerOut aTone, aTone</instrumentText>
      </instrument>
    </instrumentAssignment>
  </arrangement>
  <tables>f 1 0 1024 10 1</tables>
  <opcodeList><udo><opcodeName>Halve</opcodeName><outTypes>a</outTypes><inTypes>a</inTypes>
    <codeBody>aIn xin
xout aIn * 0.5</codeBody></udo></opcodeList>
  <mixer><enabled>true</enabled><extraRenderTime>0</extraRenderTime>
    <channelList list="channels">
      <channel><name>1</name><outChannel>Master</outChannel><level>0</level></channel>
      <channel association="second"><name>Second</name><outChannel>Master</outChannel><level>0</level>
        <effectsChain bin="post"><send><sendChannel>Room</sendChannel><level>0.25</level><enabled>true</enabled></send></effectsChain>
      </channel>
    </channelList>
    <channelList list="subChannels">
      <channel><name>Room</name><outChannel>Master</outChannel><level>0</level>
        <effectsChain bin="pre"><effect><name>Trim</name><enabled>true</enabled><numIns>2</numIns><numOuts>2</numOuts>
          <code>aout1 = ain1 * 0.625
aout2 = ain2 * 0.625</code></effect></effectsChain>
      </channel>
    </channelList>
    <channel><name>Master</name><outChannel>Master</outChannel><level>0</level></channel>
  </mixer>"#,
    );
    swap(
        &xml,
        r#"<track name="Second" uniqueId="second"/>"#,
        r#"<track name="Second" uniqueId="second"><instrument type="blue.orchestra.GenericInstrument" enabled="true">
          <name>Track voice</name><instrumentText>aTone poscil p5, p4 * 2
blueMixerOut aTone, aTone</instrumentText></instrument></track>"#,
    )
}

#[test]
fn whole_project_graphs_are_prepared_with_live_controls() {
    let doc = load(&graph());
    let (score, plan) = doc.prepare_clips(true, ClipHost::default()).unwrap();
    let csd = &score.startup.csd_text;
    for expected in [
        "instr 1",
        "instr 2",
        "instr 3",
        "opcode Halve",
        "f 1 0 1024 10 1",
        "0.625",
        ";@blue-clip-targets 1 2 3",
    ] {
        assert!(csd.contains(expected), "{expected}\n{csd}");
    }
    // The Track's instrument takes its own clips whatever p1 they name.
    let by_track = |key| {
        score
            .clips
            .iter()
            .filter(move |clip| clip.track_key == key)
            .map(|clip| clip.events[0].pfields[0])
            .collect::<Vec<_>>()
    };
    assert_eq!(by_track(1), [1.]);
    assert_eq!(by_track(2), [3., 3.]);
    assert!(score.startup.meter_binding_map.is_some());
    assert!(score.startup.mixer_gate_bindings.is_some());
    assert_eq!(plan.playback.csd_text, score.startup.csd_text);
    assert_eq!(plan.controls.len(), score.startup.parameters.len());
    // Volumes and the Send amount stay live.
    assert!(!plan.controls.is_empty());
    assert!(plan.controls.iter().all(|control| !control.manual_locked));
}

#[test]
fn a_blue_x7_voice_plays_its_clips() {
    let mut doc = load(PROJECT);
    let patch = doc.arrangement_patch(ArrangementEdit::AddBlueX7 {});
    doc.submit(ProjectOperation::Arrangement(patch)).unwrap();
    let (score, plan) = doc.prepare_clips(false, ClipHost::default()).unwrap();
    assert!(score.startup.csd_text.contains(";@blue-clip-targets 1 2"));
    assert!(plan.controls.len() > 100);
}

#[test]
fn automated_controls_start_at_beat_zero_and_need_a_score_without_events() {
    let automated = swap(
        &graph(),
        "<channel><name>Master</name><outChannel>Master</outChannel><level>0</level></channel>",
        r#"<channel><name>Master</name><outChannel>Master</outChannel><level>0</level>
          <parameter name="Volume" label="dB" uniqueId="master" min="-96" max="12" value="0" bdresolution="-1" automationEnabled="true">
            <line version="2" min="-96" max="12" bdresolution="-1"><linePoint x="0" y="-6"/><linePoint x="4" y="-18"/></line>
          </parameter></channel>"#,
    );
    let ranged = swap(
        &automated,
        "</blueData>",
        "<renderStartTime>4</renderStartTime></blueData>",
    );
    for xml in [&automated, &ranged] {
        let (_, plan) = load(xml).prepare_clips(false, ClipHost::default()).unwrap();
        let master = plan
            .controls
            .iter()
            .find(|control| control.parameter_id == "master")
            .unwrap();
        assert!(master.manual_locked);
        assert_eq!((master.value, master.automation.is_none()), (-6., true));
    }
    let scored = swap(
        &automated,
        r#"<track name="First" uniqueId="first"/>"#,
        r#"<track name="First" uniqueId="first"><soundObject type="blue.soundObject.GenericScore">
          <startTime>0</startTime><subjectiveDuration>1</subjectiveDuration><score>i1 0 1 220 0.1</score></soundObject></track>"#,
    );
    let error = load(&scored).prepare_clip_score().unwrap_err();
    assert!(error.message.contains("Score automation"), "{error}");
}

#[test]
fn material_the_launcher_would_drop_is_refused_by_name() {
    let edit = |from, to| swap(PROJECT, from, to);
    for (xml, reason) in [
        (
            edit("t 0 240", "t 0 240\ni 1 0 1 220 0.1"),
            "Global Score: i 1 0 1",
        ),
        (edit("t 0 240", "t 0 240 4 120"), "tempo"),
        (
            edit("</arrangement>", "</arrangement><tables>i 1 0 1</tables>"),
            "Tables",
        ),
        (
            edit(
                "<instrumentText>aTone",
                "<globalSco>i 1 0 1</globalSco><instrumentText>aTone",
            ),
            "instrument's Global Score",
        ),
        (
            low(
                "External",
                "<text>i1 0 1 220 0.1</text><commandLine>echo</commandLine>",
            ),
            "external runtime",
        ),
        (
            edit(
                r#"<track name="First" uniqueId="first"/>"#,
                r#"<track name="First" uniqueId="first"><soundObject type="blue.soundObject.GenericScore">
          <startTime>0</startTime><subjectiveDuration>1</subjectiveDuration><score>i1 0 1 220 0.1</score></soundObject></track>"#,
            )
            .replacen(
                "</score>\n",
                r#"<noteProcessorChain><noteProcessor type="blue.noteProcessor.AddProcessor"><pfield>4</pfield><value>1</value></noteProcessor></noteProcessorChain></score>
"#,
                1,
            ),
            "Score note processors",
        ),
    ] {
        let doc = load(&xml);
        let error = doc.prepare_clip_score().unwrap_err();
        assert!(error.message.contains(reason), "{reason}: {error}");
    }
}

#[test]
fn scripts_need_the_launch_permission_before_anything_runs() {
    let python_processor = swap(
        PROJECT,
        r#"<track name="Second" uniqueId="second"/>"#,
        r#"<track name="Second" uniqueId="second"><noteProcessorChain><noteProcessor type="blue.noteProcessor.PythonProcessor"><code>pass</code></noteProcessor></noteProcessorChain></track>"#,
    );
    let instrument = swap(PROJECT, "GenericInstrument", "JavaScriptInstrument");
    for (xml, javascript, java, runtime) in [
        (
            low("JavaScriptObject", "<javaScriptCode>x</javaScriptCode>"),
            false,
            true,
            "a javascript runtime",
        ),
        (
            low("PythonObject", "<pythonCode>x</pythonCode>"),
            true,
            false,
            "a python runtime",
        ),
        (python_processor, true, false, "a python runtime"),
        (instrument, false, true, "a javascript runtime"),
    ] {
        let doc = load(&xml);
        let mut calls = 0;
        let mut host = |_: HostRequest| {
            calls += 1;
            Err(String::new())
        };
        let error = doc
            .prepare_clips(
                false,
                ClipHost {
                    javascript,
                    java,
                    callback: Some(&mut host),
                    ..Default::default()
                },
            )
            .unwrap_err();
        assert!(error.message.contains(runtime), "{error}");
        assert_eq!(calls, 0, "{runtime}");
        assert!(
            doc.check_clip_playback("loop", None).unwrap().is_empty(),
            "Check Playback does not run scripts"
        );
    }
}

#[test]
fn permitted_scripts_generate_the_clip() {
    let doc = load(&low(
        "JavaScriptObject",
        "<javaScriptCode>x</javaScriptCode>",
    ));
    let mut host = |request: HostRequest| match request {
        HostRequest::Script { language, .. } if language == "javascript" => Ok(HostReply::Text {
            text: "i1 0 1 550 0.1".into(),
        }),
        _ => Err("unexpected".into()),
    };
    let (score, _) = doc
        .prepare_clips(
            false,
            ClipHost {
                javascript: true,
                callback: Some(&mut host),
                ..Default::default()
            },
        )
        .unwrap();
    assert_eq!(score.clips[0].events[0].pfields[3], 550.);
}

#[test]
fn an_unrelated_on_load_script_needs_no_grant() {
    let xml = swap(
        PROJECT,
        "</blueData>",
        r#"<liveData><liveObjectBins columns="1" rows="1"><bin><liveObject uniqueId="cell"><enabled>false</enabled>
          <soundObject type="blue.soundObject.PythonObject" onLoadProcessable="true"><name>Python</name>
          <pythonCode>x</pythonCode></soundObject></liveObject></bin></liveObjectBins></liveData></blueData>"#,
    );
    let mut calls = 0;
    let mut host = |_: HostRequest| {
        calls += 1;
        Err(String::new())
    };
    load(&xml)
        .prepare_clips(
            false,
            ClipHost {
                callback: Some(&mut host),
                ..Default::default()
            },
        )
        .unwrap();
    assert_eq!(calls, 0);
}

#[test]
fn lengths_in_seconds_follow_the_launcher_tempo() {
    let doc = load(&swap(
        PROJECT,
        "<subjectiveDuration>4</subjectiveDuration>",
        r#"<subjectiveDuration type="SECONDS"><totalSeconds>4</totalSeconds></subjectiveDuration>"#,
    ));
    // Sixteen beats at the Global Score tempo of 240.
    assert_eq!(doc.prepare_clip_score().unwrap().clips[0].length_beats, 16.);
    assert!(doc.check_clip_playback("loop", None).unwrap().is_empty());
}

#[test]
fn clip_scripts_run_before_instrument_scripts() {
    let xml = low("JavaScriptObject", "<javaScriptCode>x</javaScriptCode>")
        .replace("GenericInstrument", "JavaScriptInstrument");
    let mut phases = vec![];
    let mut host = |request: HostRequest| match request {
        HostRequest::Script { phase, .. } => {
            let text = if phase == "instrument" {
                "outs p4, p4"
            } else {
                "i1 0 1 550 0.1"
            };
            phases.push(phase);
            Ok(HostReply::Text { text: text.into() })
        }
        _ => Err("unexpected".into()),
    };
    load(&xml)
        .prepare_clips(
            false,
            ClipHost {
                javascript: true,
                callback: Some(&mut host),
                ..Default::default()
            },
        )
        .unwrap();
    assert_eq!(phases, ["score", "instrument"]);
}

#[test]
fn a_fraction_names_an_instance_of_an_enabled_instrument() {
    let xml = |p1: &str| {
        swap(
            PROJECT,
            "i1 0 3.9 220 0.12",
            &format!("i{p1} 0 3.9 220 0.12"),
        )
    };
    let score = load(&xml("1.5")).prepare_clip_score().unwrap();
    assert_eq!(score.clips[0].events[0].pfields[0], 1.5);
    for p1 in ["2.5", "-1.5"] {
        assert!(load(&xml(p1)).prepare_clip_score().is_err(), "{p1}");
    }
}

#[test]
fn audio_file_and_machine_clips_are_refused_by_name() {
    let start = PROJECT
        .find(r#"<soundObject type="blue.soundObject.GenericScore">"#)
        .unwrap();
    let end = start + PROJECT[start..].find("</soundObject>").unwrap() + "</soundObject>".len();
    let audio = format!(
        "{}<audioClip><name>Take</name><audioFile>take.wav</audioFile><duration>4</duration></audioClip>{}",
        &PROJECT[..start],
        &PROJECT[end..]
    );
    let machine = format!(
        r#"{}<soundObject type="blue.soundObject.Machine">
          <startTime>0</startTime><subjectiveDuration>4</subjectiveDuration><timeBehavior>2</timeBehavior>
          <outputMode>SCORE</outputMode>
          <instrument type="blue.orchestra.BlueSynthBuilder"><name>Private</name></instrument>
          <scoreGeneration mode="SCRIPT" languageType="JAVASCRIPT"><code>x</code><noteText/><commandLine/></scoreGeneration>
          <comment/></soundObject>{}"#,
        &PROJECT[..start],
        &PROJECT[end..]
    );
    for (xml, reason) in [
        (audio, "Audio bins do not support shared synth playback."),
        (machine, "cannot trigger this Machine"),
    ] {
        let error = load(&xml).prepare_clip_score().unwrap_err();
        assert!(
            error.message.contains(reason) && error.message.contains(r#"bin "low""#),
            "{error}"
        );
    }
}

fn literal(text: &str) -> String {
    low(
        "Machine",
        &format!(
            r#"<outputMode>SCORE</outputMode>
        <instrument type="blue.orchestra.BlueSynthBuilder"><name>Unused</name></instrument>
        <scoreGeneration mode="CSOUND_SCORE" languageType="PYTHON"><code>inactive</code><noteText>{text}</noteText><commandLine/></scoreGeneration>
        <comment/>"#
        ),
    )
}

fn private_machine() -> String {
    literal("")
        .replace(">SCORE<", ">AUDIO<")
        .replace("<name>Unused</name>", "<name>Private</name><instrumentText>aTone poscil 0.12, 220\nouts aTone, aTone</instrumentText>")
}

fn track_machine(xml: &str, text: &str) -> String {
    let template = literal(text);
    let (_, object) = template.split_once("<soundObject ").unwrap();
    let (body, _) = object.split_once("</soundObject>").unwrap();
    swap(
        xml,
        r#"<track name="First" uniqueId="first"/>"#,
        &format!(
            r#"<track name="First" uniqueId="first"><soundObject {body}</soundObject></track>"#
        ),
    )
}

#[test]
fn track_machine_handoff_retains_public_notes_and_private_bin_across_reload() {
    let xml = track_machine(&private_machine(), "i1.5 0.5 1.25 330 0.12").replacen(
        "<startTime>0</startTime>",
        "<startTime>2</startTime>",
        1,
    );
    let doc = load(&xml);
    let saved = doc.project().unwrap().checked_save_xml().unwrap();
    for source in [doc, load(&saved)] {
        let before = source.revision();
        assert!(source.check_clip_playback("loop", None).unwrap().is_empty());
        let graph = source.prepare_clip_score().unwrap();
        assert_eq!(graph.score_track_keys, [1]);
        assert_eq!(graph.events[0].pfields, [1.5, 2.5, 1.25, 330., 0.12]);
        assert_eq!(graph.events[0].end_beat, 3.75);
        assert_eq!(graph.clips[0].events[0].pfields, [2., 0., 4.]);
        assert_eq!(source.revision(), before);
        assert_eq!(source.project().unwrap().checked_save_xml().unwrap(), saved);
    }
}

#[test]
fn track_machine_handoff_refuses_unsafe_scores_before_host_use() {
    let valid = track_machine(PROJECT, "i1 0 1 330 0.12");
    let too_many = "i1 0 1 330 0.12\n".repeat(65);
    for (case, reason) in [
        (track_machine(&private_machine(), "i2.5 0 1 330 0.12"), "p1"),
        (track_machine(PROJECT, &too_many), "64 starts"),
        (valid.replace(">SCORE<", ">BOTH<"), "Machine"),
        (valid.replace(">SCORE<", ">AUDIO<"), "Machine"),
        (valid.replace("CSOUND_SCORE", "SCRIPT"), "Machine"),
        (
            valid.replace("GenericInstrument", "JavaScriptInstrument"),
            "without scripts",
        ),
    ] {
        let doc = load(&case);
        let diagnostics = doc.check_clip_playback("loop", Some("low")).unwrap();
        assert_eq!(diagnostics.len(), 1, "{case}");
        assert_eq!(diagnostics[0].clip_id, "low");
        assert!(diagnostics[0].message.contains(reason), "{diagnostics:?}");
        let error = doc
            .prepare_clips(
                false,
                ClipHost {
                    java: true,
                    javascript: true,
                    external: true,
                    callback: Some(&mut |_| panic!("a rejected Score cannot invoke a host")),
                    ..Default::default()
                },
            )
            .unwrap_err();
        assert!(error.message.contains(reason), "{error}");
    }

    let recording = include_str!("../../blue-host/tests/fixtures/audio-bin.blue");
    let doc = load(&track_machine(recording, "i1 0 1 330 0.12"));
    let diagnostic = doc.check_clip_playback("hit", Some("take")).unwrap();
    assert!(diagnostic[0].message.contains("Score"));
    assert!(
        doc.prepare_audio_bin(false, &mut |_| panic!("no reader grant"))
            .is_err()
    );
}

#[test]
fn track_machine_handoff_checks_score_audio_on_a_sounding_sibling() {
    let xml = track_machine(PROJECT, "i1 0 1 330 0.12").replace(
        r#"<track name="Second" uniqueId="second"/>"#,
        r#"<track name="Second" uniqueId="second">
        <audioClip><name>Media</name><audioFile>../assets/test.wav</audioFile>
        <numChannels>2</numChannels><audioDuration>3</audioDuration><fileStart>0.25</fileStart>
        <startTime>1</startTime><duration>1</duration><looping>true</looping>
        </audioClip></track>"#,
    );
    let doc = load(&xml);
    assert!(!doc.has_audio_bins());
    let checks = doc.check_clip_playback("loop", Some("low")).unwrap();
    assert_eq!(checks.len(), 1);
    assert!(checks[0].message.contains("Score audio clips"));
    assert_eq!(
        checks[0].message,
        doc.prepare_clip_score().unwrap_err().message
    );
    let muted = load(&xml.replace(
        r#"<track name="Second""#,
        r#"<track muted="true" name="Second""#,
    ));
    assert!(
        muted
            .check_clip_playback("loop", Some("low"))
            .unwrap()
            .is_empty()
    );
    assert!(muted.prepare_clip_score().is_ok());
}

#[test]
fn track_machine_handoff_limits_public_startup_and_fractional_targets() {
    let xml = track_machine(PROJECT, "i2147483647 0 1 330 0.12").replace(
        "</arrangement>",
        r#"<instrumentAssignment arrangementId="2147483647" isEnabled="true">
        <instrument type="blue.orchestra.GenericInstrument"><name>Last</name>
        <instrumentText>aTest init 0</instrumentText></instrument></instrumentAssignment></arrangement>"#,
    );
    let doc = load(&xml);
    assert!(
        doc.check_clip_playback("loop", Some("low"))
            .unwrap()
            .is_empty()
    );
    assert_eq!(
        doc.prepare_clip_score().unwrap().events[0].pfields[0],
        f64::from(i32::MAX)
    );
    for invalid in [
        xml.replace("i2147483647 ", "i2147483647.5 "),
        xml.replace("i1 0 3.9 220", "i2147483647.5 0 3.9 220"),
    ] {
        let doc = load(&invalid);
        assert!(
            doc.check_clip_playback("loop", Some("low")).unwrap()[0]
                .message
                .contains("p1")
        );
        assert!(doc.prepare_clip_score().unwrap_err().message.contains("p1"));
    }
    let unused = load(
        &xml.replace("i2147483647 ", "i1 ")
            .replace("2147483647", "2147483648"),
    );
    assert!(
        unused
            .check_clip_playback("loop", Some("low"))
            .unwrap_err()
            .message
            .contains("2147483647")
    );
    assert!(
        unused
            .prepare_clip_score()
            .unwrap_err()
            .message
            .contains("2147483647")
    );
}

#[test]
fn track_machine_handoff_excludes_muted_and_unsoloed_score_notes() {
    let xml = track_machine(&private_machine(), "i2 0 1 330 0.12");
    for skipped in [
        xml.replace(
            r#"<track name="First""#,
            r#"<track muted="true" name="First""#,
        ),
        xml.replace(
            r#"<track name="Second""#,
            r#"<track solo="true" name="Second""#,
        ),
    ] {
        let doc = load(&skipped);
        assert!(
            doc.check_clip_playback("loop", Some("low"))
                .unwrap()
                .is_empty()
        );
        assert!(doc.prepare_clip_score().unwrap().events.is_empty());
    }
}

#[test]
fn private_machine_orders_after_disabled_and_track_voices_without_exposing_a_target() {
    let xml = private_machine()
        .replace(
            "</arrangement>",
            r#"
        <instrumentAssignment arrangementId="8" isEnabled="false">
          <instrument type="blue.orchestra.GenericInstrument"><name>Reserved</name></instrument>
        </instrumentAssignment></arrangement>"#,
        )
        .replace(
            r#"<track name="First" uniqueId="first"/>"#,
            r#"<track name="First" uniqueId="first">
        <instrument type="blue.orchestra.GenericInstrument" enabled="true">
        <name>Track</name><instrumentText>outs 0, 0</instrumentText></instrument></track>"#,
        );
    let doc = load(&xml);
    let saved = doc.project().unwrap().save_xml();
    for source in [&doc, &load(&saved)] {
        assert!(source.check_clip_playback("loop", None).unwrap().is_empty());
        let score = source.prepare_clip_score().unwrap();
        assert_eq!(score.clips[0].events[0].pfields, [10., 0., 4.]);
        assert_eq!(score.clips[1].events[0].pfields[0], 1.);
        assert!(score.startup.csd_text.contains("instr 10"));
        assert!(
            score
                .startup
                .midi_instrument_targets
                .iter()
                .all(|t| t.runtime_instrument_id != "10")
        );
        let graph = score.compiled_graph.unwrap();
        assert!(!graph.instruments.contains_key(&10));
        assert!(
            source
                .prepare_clip_updates(&graph, None)
                .unwrap()
                .unchanged_clip_ids
                .contains("low")
        );
    }
    assert_eq!(doc.project().unwrap().save_xml(), saved);
    // A public bin cannot target a private voice, including on the very same Track.
    let attack = private_machine().replace("i1 0 3.9 440", "i2 0 3.9 440");
    for xml in [
        attack.clone(),
        attack
            .replace(
                r#"trackId="second" mode="loop""#,
                r#"trackId="first" mode="loop""#,
            )
            .replace(
                r#"<clip id="high""#,
                r##"</scene><scene id="other" name="Other" color="#abcdef"><clip id="high""##,
            ),
    ] {
        let doc = load(&xml);
        assert!(
            doc.prepare_clip_score()
                .unwrap_err()
                .message
                .contains("high")
        );
    }
}

#[test]
fn private_machine_changes_wait_for_restart_and_leave_siblings_eligible() {
    use blue_data::project::{ClipMode, ClipsEdit, ClipsSlot};
    let mut doc = load(&private_machine());
    let graph = doc.prepare_clip_score().unwrap().compiled_graph.unwrap();
    let patch = doc.clips_patch(ClipsEdit::UpdateClip {
        slot: ClipsSlot {
            scene_id: "loop".into(),
            group_id: "launcher".into(),
            track_id: "first".into(),
        },
        clip_id: "low".into(),
        name: None,
        color: None,
        mode: Some(ClipMode::OneShot),
    });
    let edit = doc.submit(ProjectOperation::Clips(patch)).unwrap().unwrap();
    let batch = doc.prepare_clip_updates(&graph, None).unwrap();
    assert!(batch.updates.is_empty());
    assert_eq!(batch.refusals.len(), 1);
    assert_eq!(batch.refusals[0].clip_id, "low");
    assert!(batch.refusals[0].reason.contains("Stop"));
    assert!(batch.unchanged_clip_ids.contains("high"));
    assert!(!doc.prepare_clip_score().unwrap().clips[0].looping);
    let undo = doc.replay(&edit.inverse).unwrap();
    assert!(
        doc.prepare_clip_updates(&graph, None)
            .unwrap()
            .unchanged_clip_ids
            .contains("low")
    );
    doc.replay(&undo.inverse).unwrap();
    assert_eq!(
        doc.prepare_clip_updates(&graph, None).unwrap().refusals[0].clip_id,
        "low"
    );
}

#[test]
fn private_machine_replacement_waits_while_a_sibling_refreshes_across_history() {
    use blue_data::project::{ClipMode, ClipsEdit, ClipsExpected, ClipsSlot};
    let slot = |track: &str| ClipsSlot {
        scene_id: "loop".into(),
        group_id: "launcher".into(),
        track_id: track.into(),
    };
    let mut doc = load(&private_machine());
    let startup = doc.prepare_clip_score().unwrap();
    let graph = startup.compiled_graph.as_ref().unwrap();
    let original = doc.copy_clip_xml(&slot("first"), "low").unwrap();
    let replacement = doc.clips_patch(ClipsEdit::PasteClip {
        slot: slot("first"),
        expected: ClipsExpected::Clip {
            clip_id: "low".into(),
        },
        xml: swap(&original, "poscil 0.12, 220", "poscil 0.12, 330"),
        mode: ClipMode::Loop,
    });
    let replace = doc
        .submit(ProjectOperation::Clips(replacement))
        .unwrap()
        .unwrap();
    let sibling = doc.clips_patch(ClipsEdit::SetClipText {
        slot: slot("second"),
        clip_id: "high".into(),
        text: "i1 0 1 550 0.12".into(),
    });
    let edit = doc
        .submit(ProjectOperation::Clips(sibling))
        .unwrap()
        .unwrap();
    let check = |doc: &ProjectDocument| {
        let batch = doc.prepare_clip_updates(graph, None).unwrap();
        assert_eq!(batch.refusals.len(), 1);
        let new_id = &batch.refusals[0].clip_id;
        assert_ne!(new_id, "low");
        assert!(batch.refusals[0].reason.contains("Stop"));
        assert!(!batch.present_clip_ids.contains("low"));
        assert!(batch.unchanged_clip_ids.contains("short"));
        assert_eq!(batch.updates.len(), 1);
        assert_eq!(batch.updates[0].clip_id, "high");
        assert_eq!(batch.updates[0].events[0].pfields, [1., 0., 1., 550., 0.12]);
        let fresh = doc.prepare_clip_score().unwrap();
        let voice = fresh
            .clips
            .iter()
            .find(|clip| &clip.clip_id == new_id)
            .unwrap();
        assert_eq!(voice.events[0].pfields, [2., 0., 4.]);
        assert!(fresh.startup.csd_text.contains("poscil 0.12, 330"));
        assert!(!fresh.startup.csd_text.contains("poscil 0.12, 220"));
        assert!(startup.startup.csd_text.contains("poscil 0.12, 220"));
        new_id.clone()
    };
    let new_id = check(&doc);
    let undo_sibling = doc.replay(&edit.inverse).unwrap();
    let undo_replace = doc.replay(&replace.inverse).unwrap();
    let restored = doc.prepare_clip_updates(graph, None).unwrap();
    assert!(restored.refusals.is_empty());
    assert_eq!(restored.unchanged_clip_ids.len(), 3);
    assert_eq!(doc.copy_clip_xml(&slot("first"), "low").unwrap(), original);
    doc.replay(&undo_replace.inverse).unwrap();
    doc.replay(&undo_sibling.inverse).unwrap();
    assert_eq!(check(&doc), new_id);
}

#[test]
fn private_machine_last_engine_number_is_available_only_to_the_first_claim() {
    let xml = private_machine().replace(
        "</arrangement>",
        r#"
        <instrumentAssignment arrangementId="2147483646" isEnabled="false">
        <instrument type="blue.orchestra.GenericInstrument"><name>Reserved</name></instrument>
        </instrumentAssignment></arrangement>"#,
    );
    let first = load(&xml).prepare_clip_score().unwrap();
    assert_eq!(first.clips[0].events[0].pfields[0], f64::from(i32::MAX));
    let body = xml
        .split_once("<outputMode>")
        .unwrap()
        .1
        .split_once("</soundObject>")
        .unwrap()
        .0;
    let both = load(
        &xml.replacen(
            "blue.soundObject.GenericScore",
            "blue.soundObject.Machine",
            1,
        )
        .replace(
            "<score>i1 0 3.9 440 0.12</score>",
            &format!("<outputMode>{body}"),
        ),
    );
    assert!(
        both.check_clip_playback("loop", Some("low"))
            .unwrap()
            .is_empty()
    );
    let issues = both.check_clip_playback("loop", None).unwrap();
    assert_eq!(issues.len(), 1);
    assert_eq!(issues[0].clip_id, "high");
    assert!(issues[0].message.contains("Renumber"));
    assert!(
        both.prepare_clip_score()
            .unwrap_err()
            .message
            .contains("high")
    );
}

#[test]
fn private_machine_claim_failure_cannot_block_a_selected_or_running_literal_sibling() {
    use blue_data::project::{ClipMode, ClipsEdit, ClipsExpected, ClipsSlot};
    let slot = |track: &str| ClipsSlot {
        scene_id: "loop".into(),
        group_id: "launcher".into(),
        track_id: track.into(),
    };
    let private = load(&private_machine())
        .copy_clip_xml(&slot("first"), "low")
        .unwrap();
    let base = literal("i1 0 1 220 0.12");
    let reserve = |id: &str| {
        base.replace(
            "</arrangement>",
            &format!(
                r#"
        <instrumentAssignment arrangementId="{id}" isEnabled="false">
        <instrument type="blue.orchestra.GenericInstrument"><name>Reserved</name></instrument>
        </instrumentAssignment></arrangement>"#
            ),
        )
    };
    for (xml, reason) in [
        (
            base.replace(
                "</blueData>",
                "<mixer><enabled>true</enabled></mixer></blueData>",
            ),
            "disabled mixer",
        ),
        (reserve("2147483647"), "Renumber"),
        (reserve("4294967294"), "Renumber"),
        (reserve("4294967295"), "Renumber"),
        (reserve("99999999999999999999"), "Renumber"),
    ] {
        let mut doc = load(&xml);
        let graph = doc.prepare_clip_score().unwrap().compiled_graph.unwrap();
        let paste = doc.clips_patch(ClipsEdit::PasteClip {
            slot: slot("second"),
            expected: ClipsExpected::Clip {
                clip_id: "high".into(),
            },
            xml: private.clone(),
            mode: ClipMode::Loop,
        });
        doc.submit(ProjectOperation::Clips(paste)).unwrap().unwrap();
        assert!(
            doc.check_clip_playback("loop", Some("low"))
                .unwrap()
                .is_empty()
        );
        let issues = doc.check_clip_playback("loop", None).unwrap();
        assert_eq!(issues.len(), 1);
        assert!(issues[0].message.contains(reason), "{issues:?}");
        let error = doc.prepare_clip_score().unwrap_err();
        assert!(error.message.contains(reason), "{error}");
        assert!(error.message.contains(&issues[0].clip_id), "{error}");
        let edit = doc.clips_patch(ClipsEdit::SetClipText {
            slot: slot("first"),
            clip_id: "low".into(),
            text: "i1 0 1 330 0.12".into(),
        });
        doc.submit(ProjectOperation::Clips(edit)).unwrap().unwrap();
        let batch = doc.prepare_clip_updates(&graph, None).unwrap();
        assert_eq!(batch.refusals.len(), 1);
        assert_eq!(batch.refusals[0].clip_id, issues[0].clip_id);
        assert_eq!(batch.updates.len(), 1);
        assert_eq!(batch.updates[0].clip_id, "low");
        assert_eq!(batch.updates[0].events[0].pfields[3], 330.);
    }
}

#[test]
fn private_machine_refusals_name_the_bin_before_host_use() {
    let xml = private_machine();
    for rejected in [
        xml.replace("GenericInstrument", "JavaScriptInstrument"),
        xml.replace(">AUDIO<", ">BOTH<").replace("CSOUND_SCORE", "SCRIPT"),
        xml.replace("<name>Private</name>", "<name>Private</name><alwaysOnInstrumentText>helper</alwaysOnInstrumentText>"),
        xml.replace("<name>Private</name>", "<name>Private</name><globalOrc>giTest init 0</globalOrc>"),
        xml.replace("<name>Private</name>", r#"<name>Private</name><parameterList><parameter uniqueId="gain" name="gain" min="0" max="1" value="0.2"/></parameterList>"#),
        xml.replace("<outputMode>", r#"<noteProcessorChain><noteProcessor type="blue.noteProcessor.AddProcessor"><pfield>4</pfield><value>1</value></noteProcessor></noteProcessorChain><outputMode>"#),
        xml.replace("</blueData>", "<mixer><enabled>true</enabled></mixer></blueData>"),
    ] {
        let doc = load(&rejected);
        let diagnostic = doc.check_clip_playback("loop", Some("low")).unwrap();
        assert_eq!(diagnostic.len(), 1, "{rejected}");
        assert_eq!(diagnostic[0].clip_id, "low");
        let mut callback = |_:HostRequest| panic!("unexpected host request");
        let error = doc.prepare_clips(false, ClipHost {callback:Some(&mut callback), javascript:true, java:true, ..Default::default()}).unwrap_err();
        assert!(error.message.contains("low"), "{error}");
    }
}

#[test]
fn literal_machine_preflight_launch_and_incremental_generation_agree() {
    let xml = literal("i1 0 1 220 0.12\ni1 2 1 440 0.12");
    let doc = load(&xml);
    assert!(
        doc.check_clip_playback("loop", Some("low"))
            .unwrap()
            .is_empty()
    );
    let plan = doc.prepare_clip_score().unwrap();
    let graph = plan.compiled_graph.as_ref().unwrap();
    let batch = doc
        .prepare_clip_updates(graph, Some(&["low".into()].into()))
        .unwrap();
    assert_eq!(batch.updates[0].events, plan.clips[0].events);
    assert_eq!(plan.clips[0].events[1].pfields, [1., 2., 1., 440., 0.12]);
    let restored = load(&doc.project().unwrap().save_xml())
        .prepare_clip_score()
        .unwrap();
    assert_eq!(restored.clips[0].events, plan.clips[0].events);
}

#[test]
fn machine_clip_refusals_precede_all_host_callbacks() {
    let xml = literal("i1 0 1 220 0.12");
    let chain = r#"<noteProcessorChain><noteProcessor type="blue.noteProcessor.PythonProcessor"><code>pass</code></noteProcessor></noteProcessorChain>"#;
    // The first bin is otherwise authorized to execute, the second is malformed.
    let mixed = swap(
        &low("PythonObject", "<pythonCode>pass</pythonCode>"),
        "blue.soundObject.GenericScore",
        "blue.soundObject.Machine",
    );
    let broken = literal("not a note");
    let payload = broken
        .split_once("<outputMode>")
        .unwrap()
        .1
        .split_once("</soundObject>")
        .unwrap()
        .0;
    let mixed = swap(
        &mixed,
        "<score>i1 0 3.9 440 0.12</score>",
        &format!("<outputMode>{payload}"),
    );
    for (case, id) in [
        (mixed, "high"),
        // The arrangement assignment is enabled even if its instrument's
        // own flag is false. Compilation still executes that script.
        (
            xml.replace(
                r#"GenericInstrument" enabled="true"#,
                r#"JavaScriptInstrument" enabled="false"#,
            ),
            "low",
        ),
        (
            swap(&xml, "<outputMode>", &format!("{chain}<outputMode>")),
            "low",
        ),
        (
            swap(
                &xml,
                r#"<track name="First" uniqueId="first"/>"#,
                &format!(r#"<track name="First" uniqueId="first">{chain}</track>"#),
            ),
            "low",
        ),
        (swap(&xml, "<score>", &format!("<score>{chain}")), "low"),
        (literal("i88 0 1 440 0.1"), "low"),
        (literal("not a note"), "low"),
        (xml.replace(">SCORE<", ">BOTH<"), "low"),
        (xml.replace(">SCORE<", ">AUDIO<"), "low"),
        (
            xml.replace("GenericInstrument", "JavaScriptInstrument"),
            "low",
        ),
    ] {
        let doc = load(&case);
        let diagnostics = doc.check_clip_playback("loop", Some(id)).unwrap();
        assert_eq!(diagnostics.len(), 1, "{case}");
        assert_eq!(diagnostics[0].clip_id, id);
        let mut calls = 0;
        let mut callback = |_: HostRequest| {
            calls += 1;
            Err(String::new())
        };
        let error = doc
            .prepare_clips(
                false,
                ClipHost {
                    java: true,
                    javascript: true,
                    external: true,
                    callback: Some(&mut callback),
                    ..Default::default()
                },
            )
            .unwrap_err();
        assert!(error.message.contains(id), "{error}");
        assert_eq!(calls, 0);
    }
}

#[test]
fn machine_bin_refresh_is_reversible_and_keeps_other_bins() {
    use blue_data::project::{ClipsEdit, ClipsSlot};
    let mut doc = load(&literal("i1 0 1 220 0.12"));
    let graph = doc.prepare_clip_score().unwrap().compiled_graph.unwrap();
    let edit = |doc: &mut ProjectDocument, text: &str| {
        let patch = doc.clips_patch(ClipsEdit::SetClipText {
            slot: ClipsSlot {
                scene_id: "loop".into(),
                group_id: "launcher".into(),
                track_id: "first".into(),
            },
            clip_id: "low".into(),
            text: text.into(),
        });
        doc.submit(ProjectOperation::Clips(patch)).unwrap().unwrap()
    };
    let first = edit(&mut doc, "i1 0 1 330 0.12");
    let cleared = edit(&mut doc, "");
    let batch = doc.prepare_clip_updates(&graph, None).unwrap();
    assert!(batch.updates[0].events.is_empty());
    let undo = doc.replay(&cleared.inverse).unwrap();
    assert_eq!(
        doc.prepare_clip_updates(&graph, None).unwrap().updates[0].events[0].pfields[3],
        330.
    );
    let redo = doc.replay(&undo.inverse).unwrap();
    assert!(
        doc.prepare_clip_updates(&graph, None).unwrap().updates[0]
            .events
            .is_empty()
    );
    doc.replay(&redo.inverse).unwrap();
    doc.replay(&first.inverse).unwrap();
    assert!(
        doc.prepare_clip_updates(&graph, None)
            .unwrap()
            .unchanged_clip_ids
            .contains("low")
    );
    for text in ["i9 0 1 1 1".to_string(), "i1 0 1 220 0.1\n".repeat(8193)] {
        edit(&mut doc, &text);
        let batch = doc.prepare_clip_updates(&graph, None).unwrap();
        assert_eq!(batch.refusals[0].clip_id, "low");
        assert!(batch.unchanged_clip_ids.contains("high"));
    }
    edit(&mut doc, "i1 0 1 880 0.12");
    assert_eq!(
        doc.prepare_clip_updates(&graph, None).unwrap().updates[0].events[0].pfields[3],
        880.
    );
}

#[test]
fn machine_bin_retargets_before_track_and_score_processors() {
    let source = literal("i88 0 1 100 0.1");
    let track = r#"<track name="First" uniqueId="first">
      <instrument type="blue.orchestra.GenericInstrument" enabled="true"><name>Local</name>
      <instrumentText>aTone poscil p5, p4
outs aTone, aTone</instrumentText></instrument>
      <noteProcessorChain><noteProcessor type="blue.noteProcessor.MultiplyProcessor"><pfield>4</pfield><value>2</value></noteProcessor></noteProcessorChain></track>"#;
    let xml = swap(&source, r#"<track name="First" uniqueId="first"/>"#, track);
    let add = r#"<noteProcessorChain><noteProcessor type="blue.noteProcessor.AddProcessor"><pfield>4</pfield><value>1</value></noteProcessor></noteProcessorChain>"#;
    let doc = load(
        &xml.replace("<outputMode>", &format!("{add}<outputMode>"))
            .replace("<score>\n", &format!("<score>\n{add}")),
    );
    assert!(
        doc.check_clip_playback("loop", Some("low"))
            .unwrap()
            .is_empty()
    );
    let plan = doc.prepare_clip_score().unwrap();
    assert_eq!(plan.clips[0].events[0].pfields, [2., 0., 1., 203., 0.1]);
    let graph = plan.compiled_graph.unwrap();
    let batch = doc
        .prepare_clip_updates(&graph, Some(&["low".into()].into()))
        .unwrap();
    assert_eq!(batch.updates[0].events, plan.clips[0].events);
}

#[test]
fn literal_machine_requires_a_direct_bin_or_blue_live_cell() {
    use blue_data::project::BlueLiveTrigger;
    let xml = literal("i1 0 1 220 0.12");
    let sound = xml
        .split_once("<soundObject ")
        .unwrap()
        .1
        .split_once("</soundObject>")
        .unwrap()
        .0;
    let object = format!("<soundObject {sound}</soundObject>");
    let instance = low(
        "Instance",
        r#"<soundObjectReference soundObjectLibraryID="0"/>"#,
    );
    let nested = load(&instance.replace(
        "<arrangement>",
        &format!("<soundObjectLibrary>{object}</soundObjectLibrary><arrangement>"),
    ));
    assert!(
        nested
            .prepare_clip_score()
            .unwrap_err()
            .message
            .contains("Machine")
    );
    let live=load(&PROJECT.replace("</blueData>",&format!(r#"<liveData><tempo>120</tempo><liveObjectBins columns="1" rows="1"><bin>
    <liveObject uniqueId="m"><enabled>true</enabled>{object}</liveObject></bin></liveObjectBins></liveData></blueData>"#)));
    let batch = live
        .prepare_blue_live_trigger(BlueLiveTrigger::Enabled)
        .unwrap();
    assert_eq!(batch.notes.len(), 1);
    assert_eq!(batch.notes[0].duration_seconds, 0.5);
}

#[test]
fn machine_bin_cannot_name_a_sibling_tracks_generated_number() {
    let project = |target: &str| {
        swap(
            &literal(&format!("i{target} 0 1 220 0.12")),
            r#"<track name="Second" uniqueId="second"/>"#,
            r#"<track name="Second" uniqueId="second"><instrument type="blue.orchestra.GenericInstrument" enabled="true">
        <name>Track voice</name><instrumentText>aTone poscil p5, p4
outs aTone, aTone</instrumentText></instrument></track>"#,
        )
    };
    let mut doc = load(&project("1"));
    let plan = doc.prepare_clip_score().unwrap();
    // The other bin really does use its own private runtime number.
    assert_eq!(plan.clips[1].events[0].pfields[0], 2.);
    let graph = plan.compiled_graph.unwrap();
    let same = doc.prepare_clip_updates(&graph, None).unwrap();
    assert_eq!(same.unchanged_clip_ids.len(), 3);
    let mut known = graph.clip_used_targets.clone();
    known.insert("low".into(), [2].into());
    let stale = doc
        .prepare_clip_updates_incremental(&graph, None, &graph.clip_fingerprints, &known)
        .unwrap();
    assert!(!stale.unchanged_clip_ids.contains("low"));
    assert_eq!(stale.updates[0].events[0].pfields[0], 1.);
    let patch = doc.clips_patch(blue_data::project::ClipsEdit::SetClipText {
        slot: blue_data::project::ClipsSlot {
            scene_id: "loop".into(),
            group_id: "launcher".into(),
            track_id: "first".into(),
        },
        clip_id: "low".into(),
        text: "i2.25 0 1 220 0.12".into(),
    });
    doc.submit(ProjectOperation::Clips(patch)).unwrap().unwrap();
    let batch = doc.prepare_clip_updates(&graph, None).unwrap();
    assert_eq!(batch.refusals[0].clip_id, "low");
    assert!(batch.unchanged_clip_ids.contains("high"));
    for bad in [load(&project("2")), doc] {
        assert_eq!(
            bad.check_clip_playback("loop", Some("low")).unwrap()[0].clip_id,
            "low"
        );
        assert!(
            bad.prepare_clip_score()
                .unwrap_err()
                .message
                .contains("low")
        );
    }
}

#[test]
fn unsupported_sibling_is_local_but_an_already_scripted_pass_needs_replay() {
    use blue_data::project::{ClipMode, ClipsEdit, ClipsExpected, ClipsSlot};
    let slot = |id: &str| ClipsSlot {
        scene_id: "loop".into(),
        group_id: "launcher".into(),
        track_id: id.into(),
    };
    let paste = |doc: &mut ProjectDocument, track: &str, clip: &str, xml: String| {
        let op = ClipsEdit::PasteClip {
            slot: slot(track),
            expected: ClipsExpected::Clip {
                clip_id: clip.into(),
            },
            xml,
            mode: ClipMode::Loop,
        };
        doc.submit(ProjectOperation::Clips(doc.clips_patch(op)))
            .unwrap()
            .unwrap();
    };
    let mut doc = load(&literal("i1 0 1 220 0.12"));
    let graph = doc.prepare_clip_score().unwrap().compiled_graph.unwrap();
    let machine = doc.copy_clip_xml(&slot("first"), "low").unwrap();
    paste(
        &mut doc,
        "second",
        "high",
        machine.replace(">SCORE<", ">AUDIO<"),
    );
    assert!(
        doc.check_clip_playback("loop", Some("low"))
            .unwrap()
            .is_empty()
    );
    assert!(
        doc.prepare_clip_score()
            .unwrap_err()
            .message
            .contains("Machine")
    );
    let same = doc.prepare_clip_updates(&graph, None).unwrap();
    assert!(same.unchanged_clip_ids.contains("low"));
    assert_eq!(same.refusals.len(), 1);
    assert_ne!(same.refusals[0].clip_id, "low");
    let patch = doc.clips_patch(ClipsEdit::SetClipText {
        slot: slot("first"),
        clip_id: "low".into(),
        text: "i1 0 1 330 0.12".into(),
    });
    doc.submit(ProjectOperation::Clips(patch)).unwrap().unwrap();
    let batch = doc.prepare_clip_updates(&graph, None).unwrap();
    assert_eq!(batch.refusals.len(), 1);
    assert_eq!(batch.updates[0].clip_id, "low");
    assert_eq!(batch.updates[0].events[0].pfields[3], 330.);

    let mut original = load(&low("PythonObject", "<pythonCode>pass</pythonCode>"));
    let mut reply = |_: HostRequest| {
        Ok(HostReply::Text {
            text: "i1 0 1 220 0.12".into(),
        })
    };
    let (plan, _) = original
        .prepare_clips(
            false,
            ClipHost {
                java: true,
                callback: Some(&mut reply),
                ..Default::default()
            },
        )
        .unwrap();
    paste(&mut original, "first", "low", machine);
    let batch = original
        .prepare_clip_updates(&plan.compiled_graph.unwrap(), None)
        .unwrap();
    assert_eq!(batch.refusals.len(), 1);
    assert!(
        batch.refusals[0]
            .reason
            .contains("running graph used scripts")
    );
    assert!(original.prepare_clip_score().is_ok());
}

#[test]
fn audio_bin_checks_are_host_free_and_metadata_is_confined_to_the_reader() {
    let xml = include_str!("../../blue-host/tests/fixtures/audio-bin.blue");
    let doc = load(xml);
    let saved = doc.project().unwrap().save_xml();
    let revision = doc.revision();
    assert!(doc.has_audio_bins());
    let diagnostic = doc.check_clip_playback("hit", Some("take")).unwrap();
    assert_eq!(diagnostic[0].clip_id, "take");
    assert!(diagnostic[0].message.contains("grant"));
    let audio = |channels, sample_rate, frames| HostReply::Audio {
        path: "/grant/take.wav".into(),
        channels,
        sample_rate,
        frames,
    };
    for reply in [
        audio(1, 48000, 48000),
        audio(2, 44100, 48000),
        audio(2, 48000, 35999),
    ] {
        assert!(
            doc.prepare_audio_bin(false, &mut |_| Ok(reply.clone()))
                .is_err()
        );
    }
    let (graph, reader) = doc
        .prepare_audio_bin(true, &mut |request| {
            assert!(matches!(request, HostRequest::Audio{path} if path=="take.wav"));
            Ok(audio(2, 48000, 36000))
        })
        .unwrap();
    assert_eq!(graph.document, doc.document_id());
    assert_eq!(graph.revision, revision);
    assert!(graph.events.is_empty() && graph.compiled_graph.is_none());
    assert!(
        graph
            .startup
            .csd_text
            .contains(";@blue-shared-prepared-readers 1")
    );
    assert!(!graph.startup.csd_text.contains("take.wav"));
    let event = &reader.events[0];
    assert_eq!(
        (event.rendered_start, event.rendered_end, event.entry_frame),
        (0, 24000, 0)
    );
    assert_eq!(event.authored_path, "take.wav");
    assert_eq!(event.path, "/grant/take.wav");
    assert_eq!(event.pfields[4], 0.25);
    assert_eq!(graph.clips[0].events[0].pfields, event.pfields);
    assert!(!graph.clips[0].looping);
    assert_eq!(doc.project().unwrap().save_xml(), saved);
    assert_eq!(doc.revision(), revision);
}

#[test]
fn looping_audio_bin_reuses_one_finite_reader_after_reload() {
    let xml = include_str!("../../blue-host/tests/fixtures/audio-bin.blue");
    let xml = swap(xml, "oneShot", "loop");
    let doc = load(&xml);
    let saved = doc.project().unwrap().save_xml();
    let doc = load(&saved);
    for target in [Some("take"), None] {
        let checks = doc.check_clip_playback("hit", target).unwrap();
        assert_eq!(checks.len(), 1);
        assert!(checks[0].message.contains("grant"));
    }
    let mut requests = 0;
    let (graph, reader) = doc
        .prepare_audio_bin(false, &mut |request| {
            assert!(matches!(request, HostRequest::Audio {path} if path == "take.wav"));
            requests += 1;
            Ok(HostReply::Audio {
                path: "/grant/take.wav".into(),
                channels: 2,
                sample_rate: 48000,
                frames: 48000,
            })
        })
        .unwrap();
    assert_eq!(requests, 1);
    assert_eq!(graph.clips.len(), 1);
    let cell = &graph.clips[0];
    assert!(cell.looping);
    assert_eq!(cell.length_beats, 0.5);
    assert_eq!(cell.events.len(), 1);
    assert_eq!(reader.events.len(), 1);
    let binding = &reader.events[0];
    assert_eq!(cell.events[0].pfields, binding.pfields);
    assert_eq!((binding.rendered_start, binding.rendered_end), (0, 24000));
    assert_eq!((binding.pfields[4], binding.pfields[6]), (0.25, 0.5));
    assert_eq!(doc.project().unwrap().save_xml(), saved);
}

#[test]
fn audio_bin_loop_period_must_span_whole_blocks_at_the_project_rate() {
    let xml = include_str!("../../blue-host/tests/fixtures/audio-bin.blue");
    for tempo in [60, 137] {
        for frames in [48, 64, 96, 128, 129, 192] {
            let duration = (f64::from(frames) / 48000.).to_string();
            let xml = xml.replace("<score>", &format!(
                r#"<score><timeContext><tempoMap><enabled>true</enabled><tempoPoint beat="0" tempo="{tempo}"/></tempoMap></timeContext>"#
            )).replace(">0.25<", ">0<").replace("0.75", &duration).replace(">0.5<", &format!(">{duration}<"));
            for mode in ["oneShot", "loop"] {
                let doc = load(&swap(&xml, "oneShot", mode));
                let check = doc.check_clip_playback("hit", None).unwrap();
                if mode == "loop" && !matches!(frames, 128 | 192) {
                    let error = doc
                        .prepare_audio_bin(false, &mut |_| panic!("unexpected media request"))
                        .unwrap_err();
                    assert!(error.message.contains("control periods"), "{error:?}");
                    assert_eq!(check[0].message, error.message);
                } else {
                    assert!(check[0].message.contains("grant"), "{check:?}");
                    let (score, reader) = doc
                        .prepare_audio_bin(false, &mut |_| {
                            Ok(HostReply::Audio {
                                path: "/grant/take.wav".into(),
                                channels: 2,
                                sample_rate: 48000,
                                frames: 48000,
                            })
                        })
                        .unwrap();
                    assert_eq!(reader.events[0].rendered_end, frames as u64);
                    assert_eq!(score.clips[0].looping, mode == "loop");
                    assert!(
                        (score.clips[0].length_beats * 60. / f64::from(tempo) * 48000.
                            - f64::from(frames))
                        .abs()
                            < 1e-9
                    );
                }
            }
        }
    }
}

#[test]
fn wrong_audio_bin_profiles_are_refused_before_host_access() {
    let xml = include_str!("../../blue-host/tests/fixtures/audio-bin.blue");
    for (from, to) in [
        ("<fileStart>0.25", "<fileStart>0.2500000001"),
        ("triggerFromStart", "legatoFromProject"),
        ("<numChannels>2", "<numChannels>1"),
        ("<channels>2", "<channels>1"),
        ("take.wav", "take.flac"),
        (
            "</audioClip>",
            r#"<audioProcessing version="1" reverse="true"/></audioClip>"#,
        ),
        ("</audioClip>", "<fadeIn>0.1</fadeIn></audioClip>"),
        (
            "<score>",
            r#"<score><timeContext><tempoMap><enabled>true</enabled><tempoPoint beat="0" tempo="60" curve="LINEAR"/><tempoPoint beat="0.45" tempo="61"/></tempoMap></timeContext>"#,
        ),
        (
            "<score>",
            "<globalOrcSco><globalOrc>giTone = 1</globalOrc></globalOrcSco><score>",
        ),
    ] {
        let doc = load(&swap(xml, from, to));
        assert!(
            doc.prepare_audio_bin(false, &mut |_| panic!("unexpected host call for {to}"))
                .is_err(),
            "{to}"
        );
        assert!(
            !doc.check_clip_playback("hit", None)
                .is_ok_and(|d| d.is_empty())
        );
    }
}

#[test]
fn audio_scene_matches_score_order_and_qualifies_every_bin_before_capture() {
    let xml = include_str!("../../blue-host/tests/fixtures/audio-scene.blue");
    let saved = load(xml).project().unwrap().save_xml();
    for input in [xml, saved.as_str()] {
        let doc = load(input);
        let checks = doc.check_clip_playback("hit", None).unwrap();
        assert_eq!(checks.len(), 2);
        assert!(checks.iter().all(|d| d.message.contains("grant")));
        let (score, readers) = doc
            .prepare_audio_bin(false, &mut |request| {
                let HostRequest::Audio { path } = request else {
                    panic!("unexpected host call")
                };
                Ok(HostReply::Audio {
                    path: format!("/media/{path}"),
                    sample_rate: 48000,
                    channels: 2,
                    frames: 48000,
                })
            })
            .unwrap();
        assert_eq!(score.tracks, [1, 2]);
        assert_eq!(readers.events.len(), 2);
        assert_eq!(readers.end_beat, 1.);
        assert!(
            score
                .startup
                .csd_text
                .contains(";@blue-shared-prepared-readers 1 2\n")
        );
        assert!(!score.startup.csd_text.contains(".wav"));
        for (id, track, frames) in [("take", 2, 24000), ("echo", 1, 48000)] {
            let bin = score.clips.iter().find(|c| c.clip_id == id).unwrap();
            let event = readers
                .events
                .iter()
                .find(|e| e.media_id == bin.instance_id)
                .unwrap();
            assert_eq!(bin.track_key, track);
            assert!(bin.looping);
            assert_eq!(event.track_key, track);
            assert_eq!(event.rendered_end, frames);
            assert_eq!(event.path, format!("/media/{id}.wav"));
            assert_eq!(event.pfields[0], f64::from(track));
            assert_eq!(event.pfields, bin.events[0].pfields);
        }
        assert_ne!(readers.events[0].media_id, readers.events[1].media_id);
        assert_eq!(doc.project().unwrap().save_xml(), saved);
    }
    // The loader sorts cells by Track. Reject the last bin before capturing
    // the earlier one, even when the rest of the graph qualifies.
    for bad in [
        swap(xml, "take.wav", "take.flac"),
        swap(&swap(xml, "0.75", "0.5"), ">0.5<", ">0.25<"),
    ] {
        let doc = load(&bad);
        let err = doc
            .prepare_audio_bin(false, &mut |_| panic!("partial capture"))
            .unwrap_err();
        assert!(err.message.contains("take"));
        assert_eq!(
            doc.check_clip_playback("hit", Some("take")).unwrap()[0].message,
            err.message
        );
    }
}

#[test]
fn audio_scene_checks_the_entire_meter_grid_before_requesting_media() {
    use std::fmt::Write;
    let xml = include_str!("../../blue-host/tests/fixtures/audio-scene.blue");
    let mut meters = String::new();
    for bar in 1..=1025 {
        let beats = 3 + bar % 2;
        write!(meters, "<measureMeterPair><measureNumber>{bar}</measureNumber><meter><numBeats>{beats}</numBeats><beatLength>4</beatLength></meter></measureMeterPair>").unwrap();
        if bar < 1024 {
            continue;
        }
        let doc = load(&swap(
            xml,
            "<score>",
            &format!("<score><timeContext><meterMap>{meters}</meterMap></timeContext>"),
        ));
        let checks = doc.check_clip_playback("hit", None).unwrap();
        assert_eq!(checks.len(), 2);
        let mut calls = 0;
        let prepared = doc.prepare_audio_bin(false, &mut |request| {
            calls += 1;
            let HostRequest::Audio { path } = request else {
                panic!("unexpected host request")
            };
            Ok(HostReply::Audio {
                path: format!("/grant/{path}"),
                channels: 2,
                sample_rate: 48000,
                frames: 48000,
            })
        });
        if bar == 1024 {
            assert!(checks.iter().all(|c| c.message.contains("grant")));
            let (score, _) = prepared.unwrap();
            assert_eq!(score.grid.len(), 1024);
            assert_eq!(score.grid[1023], (3581., 3.));
            assert_eq!(calls, 2);
        } else {
            assert_eq!(calls, 0);
            let error = prepared.unwrap_err();
            assert!(error.message.contains("1024 meter changes"));
            assert!(checks.iter().all(|c| c.message == error.message));
        }
    }
}

const MIXED_SCENE: &str = include_str!("../../blue-host/tests/fixtures/mixed-scene.blue");

#[test]
fn mixed_scene_separates_authored_notes_and_private_reader_targets() {
    let saved = load(MIXED_SCENE).project().unwrap().save_xml();
    let piano = swap(
        &swap(
            MIXED_SCENE,
            "blue.soundObject.GenericScore",
            "blue.soundObject.PianoRoll",
        ),
        "<score>i1 0 0.375 750 0.125</score>",
        "<noteTemplate>i1 &lt;START&gt; &lt;DUR&gt; 750 0.125</noteTemplate><pianoNote><start>0</start><duration>0.375</duration></pianoNote>",
    );
    for input in [MIXED_SCENE, saved.as_str(), piano.as_str()] {
        let doc = load(input);
        let original = doc.project().unwrap().save_xml();
        let revision = doc.revision();
        for selected in [None, Some("pulse"), Some("take")] {
            let diagnostics = doc.check_clip_playback("hit", selected).unwrap();
            assert_eq!(diagnostics.len(), if selected.is_some() { 1 } else { 3 });
            assert!(diagnostics.iter().all(|d| d.message.contains("grant")));
        }
        let mut requests = 0;
        let (score, readers) = doc
            .prepare_audio_bin(true, &mut |request| {
                let HostRequest::Audio { path } = request else {
                    panic!("unexpected runtime")
                };
                requests += 1;
                Ok(HostReply::Audio {
                    path: format!("/media/{path}"),
                    sample_rate: 48000,
                    channels: 2,
                    frames: 48000,
                })
            })
            .unwrap();
        assert_eq!(requests, 2);
        assert_eq!(score.tracks, [1, 2, 3]);
        assert_eq!(readers.events.len(), 2);
        assert_eq!(score.clips.len(), 3);
        assert!(score.events.is_empty() && score.compiled_graph.is_some());
        let csd = &score.startup.csd_text;
        assert!(csd.contains(";@blue-clip-targets 1 2 3 4\n"));
        assert!(csd.contains(";@blue-shared-prepared-readers 2 3 4\n"));
        assert!(csd.contains("aPulse poscil"));
        assert!(!csd.contains(".wav"));
        let notes = score
            .clips
            .iter()
            .find(|bin| bin.clip_id == "pulse")
            .unwrap();
        assert_eq!(notes.track_key, 2);
        assert_eq!(notes.events.len(), 1);
        assert_eq!(notes.events[0].pfields, [1., 0., 0.375, 750., 0.125]);
        for (id, key) in [("echo", 1), ("take", 3)] {
            let clip = score.clips.iter().find(|clip| clip.clip_id == id).unwrap();
            let binding = readers
                .events
                .iter()
                .find(|e| e.media_id == clip.instance_id)
                .unwrap();
            assert_ne!(clip.instance_id, notes.instance_id);
            assert_eq!((clip.track_key, binding.track_key), (key, key));
            assert_eq!(binding.path, format!("/media/{id}.wav"));
            assert_eq!(binding.pfields[0], f64::from(key + 1));
        }
        assert_eq!(doc.revision(), revision);
        assert_eq!(doc.project().unwrap().save_xml(), original);
    }
}

#[test]
fn mixed_scene_rejects_invalid_siblings_before_requesting_any_recording() {
    let note = "i1 0 0.375 750 0.125";
    for bad in [
        swap(MIXED_SCENE, "take.wav", "take.flac"),
        swap(MIXED_SCENE, "i1 0", "i2 0"),
        swap(MIXED_SCENE, note, &format!("{note}\n").repeat(63)),
        swap(MIXED_SCENE, "isEnabled=\"true\"", "isEnabled=\"false\""),
        swap(
            MIXED_SCENE,
            "blue.orchestra.GenericInstrument",
            "blue.orchestra.PythonInstrument",
        ),
    ] {
        let doc = load(&bad);
        let error = doc
            .prepare_audio_bin(false, &mut |_| panic!("partial media request"))
            .unwrap_err();
        for id in ["pulse", "take"] {
            let diagnostics = doc.check_clip_playback("hit", Some(id)).unwrap();
            assert_eq!(diagnostics[0].message, error.message);
        }
    }
}

#[test]
fn mixed_refresh_preserves_recordings_and_requalifies_after_undo() {
    use blue_data::project::{ClipsEdit, ClipsExpected, ClipsSlot};
    let mut doc = load(MIXED_SCENE);
    let (score, _) = doc
        .prepare_audio_bin(false, &mut |_| {
            Ok(HostReply::Audio {
                path: "/audio.wav".into(),
                channels: 2,
                sample_rate: 48000,
                frames: 48000,
            })
        })
        .unwrap();
    let graph = score.compiled_graph.unwrap();
    let slot = |track: &str| ClipsSlot {
        scene_id: "hit".into(),
        group_id: "launcher".into(),
        track_id: track.into(),
    };
    let notes = |document: &ProjectDocument| {
        let batch = document.prepare_clip_updates(&graph, None).unwrap();
        assert_eq!(batch.present_clip_ids.len(), 3);
        assert!(batch.unchanged_clip_ids.contains("take"));
        assert!(batch.unchanged_clip_ids.contains("echo"));
        assert_eq!(batch.updates.len(), 1);
        let update = &batch.updates[0];
        assert_eq!(update.clip_id, "pulse");
        assert_eq!(update.track_key, 2);
        update.events[0].pfields[3]
    };
    let text = |value: &str| ClipsEdit::SetClipText {
        slot: slot("keys"),
        clip_id: "pulse".into(),
        text: value.into(),
    };
    let before = doc.history_state();
    let edit = doc
        .submit(ProjectOperation::Clips(
            doc.clips_patch(text("i1 0 0.375 1500 0.125")),
        ))
        .unwrap()
        .unwrap();
    assert_eq!(notes(&doc), 1500.);
    let redo = doc.replay(&edit.inverse).unwrap();
    assert_eq!(notes(&doc), 750.);
    assert_eq!(doc.history_state(), before);
    doc.replay(&redo.inverse).unwrap();
    assert_eq!(notes(&doc), 1500.);
    for change in [
        text("i2 0 0.375 1500 0.125"),
        ClipsEdit::ClearCell {
            slot: slot("first"),
            expected: ClipsExpected::Clip {
                clip_id: "take".into(),
            },
        },
    ] {
        let edit = doc
            .submit(ProjectOperation::Clips(doc.clips_patch(change)))
            .unwrap()
            .unwrap();
        assert!(doc.prepare_clip_updates(&graph, None).is_err());
        doc.replay(&edit.inverse).unwrap();
        assert_eq!(notes(&doc), 1500.);
    }
    let other = load(MIXED_SCENE);
    assert!(other.prepare_clip_updates(&graph, None).is_err());
}
