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
            "external commands",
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
        (machine, "does not run Machine objects yet."),
    ] {
        let error = load(&xml).prepare_clip_score().unwrap_err();
        assert!(
            error.message.contains(reason) && error.message.contains(r#"bin "low""#),
            "{error}"
        );
    }
}
