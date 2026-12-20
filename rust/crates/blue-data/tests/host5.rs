use blue_data::project::{HostReply, HostRequest, ProjectDocument};

const SINE: &str = include_str!("../../../fixtures/sine.blue");

fn load(xml: &str) -> ProjectDocument {
    let mut doc = ProjectDocument::default();
    let report = doc.load_xml(xml, "host.blue", "host");
    assert!(report.ok, "{:?}", report.diagnostics);
    doc
}

#[test]
fn order_and_recovery() {
    let mut doc = load(
        &SINE
            .replace(
                "GenericScore\"",
                "JavaScriptObject\" onLoadProcessable=\"true\"",
            )
            .replace(
                "<score>i1 0 2 440 0.2</score>",
                "<javaScriptCode>run</javaScriptCode>",
            )
            .replace("GenericInstrument", "PythonInstrument"),
    );
    let before = doc.project().unwrap().save_xml();
    let mut phases = vec![];
    let csd = doc
        .compile_with_host(false, &mut |r| {
            let HostRequest::Script { phase, .. } = r else {
                panic!()
            };
            let text = if phase == "instrument" {
                "out 0"
            } else {
                "i1 0 2 100"
            };
            phases.push(phase);
            Ok(HostReply::Text { text: text.into() })
        })
        .unwrap();
    assert_eq!(phases, ["onLoad", "score", "instrument"]);
    assert!(csd.contains("i1\t0.0\t2\t100"));
    assert!(csd.contains("out 0"));
    assert!(
        doc.compile_with_host(true, &mut |_| Err("failed".into()))
            .unwrap_err()
            .message
            .contains("failed")
    );
    assert_eq!(doc.project().unwrap().save_xml(), before);
    assert!(!doc.load_xml("<", "bad", "host").ok);
    assert!(doc.compile_with_host(false, &mut |_| panic!()).is_err());
}

fn audio_reply() -> HostReply {
    HostReply::Audio {
        path: r#"C:\Music\a"b.wav"#.into(),
        channels: 2,
        sample_rate: 44100,
        frames: 88200,
    }
}

#[test]
fn seek_and_validation() {
    let source = SINE.replace("GenericScore", "AudioFile").replace(
        "<score>i1 0 2 440 0.2</score>",
        "<soundFileName>sample</soundFileName>",
    );
    let bounded = |start| {
        let range =
            format!("<renderStartTime>{start}</renderStartTime><renderEndTime>3</renderEndTime>");
        load(&source.replace("</blueData>", &format!("{range}</blueData>")))
    };
    bounded(2)
        .compile_with_host(false, &mut |_| panic!())
        .unwrap();
    let doc = bounded(1);
    let before = doc.project().unwrap().save_xml();
    for reply in [
        HostReply::Text {
            text: String::new(),
        },
        HostReply::Audio {
            path: "bad\npath".into(),
            channels: 1,
            sample_rate: 1,
            frames: 1,
        },
        HostReply::Audio {
            path: "ok".into(),
            channels: 0,
            sample_rate: 1,
            frames: 1,
        },
    ] {
        assert!(
            doc.compile_with_host(false, &mut |_| Ok(reply.clone()))
                .is_err()
        );
    }
    let csd = doc
        .compile_with_host(false, &mut |r| {
            assert_eq!(
                r,
                HostRequest::Audio {
                    path: "sample".into()
                }
            );
            Ok(audio_reply())
        })
        .unwrap();
    assert!(csd.contains(r#""C:/Music/a\"b.wav", 1, p4"#));
    assert!(csd.contains("i2\t0.0\t1\t1"));
    assert_eq!(doc.project().unwrap().save_xml(), before);
}

#[test]
fn tracks_allow_fades_but_reject_unsupported_processing_before_dispatch() {
    let tracks = r#"<trackLayerGroup uniqueId="group"><tracks><track uniqueId="track">
        <audioClip><audioFile>media/room.wav</audioFile><duration>1</duration><looping>false</looping></audioClip>
    </track></tracks></trackLayerGroup></score>"#;
    let xml = SINE.replace("  </score>", tracks);
    assert!(
        load(&xml)
            .compile_with_host(true, &mut |_| Ok(audio_reply()))
            .unwrap()
            .contains("outs aChannel1, aChannel2")
    );
    assert!(
        load(&xml.replace("<looping>false</looping>", "<fadeOut>0.1</fadeOut>"))
            .compile_with_host(false, &mut |_| Ok(audio_reply()))
            .unwrap()
            .contains("aFadeOut")
    );
    assert!(
        load(&xml.replace(
            "<looping>false</looping>",
            r#"<audioProcessing version="1" gainDb="3"/>"#
        ))
        .compile_with_host(false, &mut |_| panic!())
        .is_err()
    );
}

#[test]
fn instances_and_muted_layers() {
    let object = r#"<soundObject type="blue.soundObject.Instance"><soundObjectReference soundObjectLibraryID="a"/></soundObject>"#;
    let library = r#"<soundObjectLibrary>
        <soundObject type="blue.soundObject.ClojureObject" objRefId="a" onLoadProcessable="true">
          <clojureCode>x</clojureCode>
        </soundObject>
    </soundObjectLibrary><score>"#;
    let layers =
        format!(r#"{object}{object}</soundLayer><soundLayer muted="true">{object}</soundLayer>"#);
    let xml = SINE
        .replacen("<score>", library, 1)
        .replace("</soundLayer>", &layers);
    let doc = load(&xml);
    let mut phases = vec![];
    doc.compile_with_host(false, &mut |request| {
        let HostRequest::Script {
            phase, language, ..
        } = request
        else {
            panic!()
        };
        assert_eq!(language, "clojure");
        phases.push(phase);
        Ok(HostReply::Text {
            text: "i1 0 1".into(),
        })
    })
    .unwrap();
    assert_eq!(phases, ["onLoad", "onLoad", "onLoad", "score", "score"]);
    assert!(
        doc.compile_with_host(false, &mut |_| Ok(audio_reply()))
            .is_err()
    );
}

#[test]
fn machine_and_external_sources() {
    let sources = r#"<soundObject type="Machine"><outputMode>BOTH</outputMode>
      <instrument type="blue.orchestra.BlueSynthBuilder"><name>Private</name><instrumentText>outs 0, 0</instrumentText></instrument>
      <scoreGeneration mode="SCRIPT" languageType="JAVASCRIPT"><code>machine</code><noteText/><commandLine/></scoreGeneration>
      <comment/></soundObject><soundObject type="External"><text>source</text><commandLine>tool</commandLine></soundObject></soundLayer>"#;
    let doc = load(&SINE.replace("</soundLayer>", sources));
    let mut calls = vec![];
    let csd = doc
        .compile_with_host(true, &mut |request| {
            let HostRequest::Script {
                language,
                code,
                command,
                ..
            } = request
            else {
                panic!()
            };
            calls.push(language);
            let text = if code == "machine" {
                "i<MACHINE_ID> 0 1"
            } else {
                assert_eq!(command.as_deref(), Some("tool"));
                "i1 0 1"
            };
            Ok(HostReply::Text { text: text.into() })
        })
        .unwrap();
    assert_eq!(calls, ["javascript", "external"]);
    assert!(csd.contains("instr 2\t;Private"));
}

#[test]
fn machine_checks_required_processors_before_requesting_a_script() {
    let machine = r#"<soundObject type="Machine"><outputMode>BOTH</outputMode>
        <instrument type="blue.orchestra.BlueSynthBuilder"><name>Private</name><instrumentText>outs 0, 0</instrumentText></instrument>
        <scoreGeneration mode="SCRIPT" languageType="JAVASCRIPT"><code>source</code><noteText/><commandLine/></scoreGeneration>
        <comment/></soundObject></soundLayer>"#;
    for (processor, expected) in [
        (
            r#"<noteProcessor type="blue.noteProcessor.PythonProcessor"><code>missing</code></noteProcessor>"#,
            "PythonProcessor",
        ),
        (
            r#"<noteProcessor type="blue.noteProcessor.TuningProcessor"><scale>missing.scl</scale></noteProcessor>"#,
            "TuningProcessor",
        ),
    ] {
        let chain = format!("<noteProcessorChain>{processor}</noteProcessorChain><outputMode>");
        let doc = load(&SINE.replace("</soundLayer>", &machine.replace("<outputMode>", &chain)));
        let initial = doc.project().unwrap().save_xml();
        let error = doc
            .compile_with_host(false, &mut |_| panic!("unexpected host request"))
            .unwrap_err();
        assert!(error.message.contains(expected), "{error}");
        assert_eq!(doc.project().unwrap().save_xml(), initial);
    }
    let doc = load(&SINE.replace("</soundLayer>", machine));
    let error = doc
        .compile_with_host(false, &mut |_| {
            Ok(HostReply::Text {
                text: "i<MACHINE_ID> 0 0".into(),
            })
        })
        .unwrap_err();
    assert!(error.message.contains("positive source span"), "{error}");
}
